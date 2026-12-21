//! Stateful application engine mirroring `Sources/AppModel.swift`.
//! Purely synchronous state machine: network I/O happens on a worker thread and feeds results back in.

use crate::freshbos::FbError;
use crate::math::{
    elapsed_parts, format_hm, format_hms, project_pair_for_completion, round_for_push,
    timer_configured, timer_has_custom_date, timers_pruning_blanks, today_summary, today_total,
};
use crate::model::{
    Catalog, ColorMode, IdlePrompt, KeyCombo, PersistedState, PushRecord, RoundDirection,
    ShortcutAction, TimerDraft,
};
use crate::secrets::Secrets;
use crate::storage::{StateLoad, load_catalog, load_state, save_catalog, save_state};
use crate::time::{CivilDate, LocalClock, relative_time, try_add_secs};
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::SystemTime;

pub struct PushSubmission {
    pub timer_id: String,
    pub pushed_at: SystemTime,
    pub was_running: bool,
    pub draft_to_send: TimerDraft,
    pub requested: f64,
    pub base_url: String,
    pub token: String,
}

pub struct AppEngine {
    data_dir: Option<PathBuf>,
    pub secrets: Secrets,

    pub timers: Vec<TimerDraft>,
    pub current_id: String,
    pub last_pushed: Option<TimerDraft>,
    pub push_log: Vec<PushRecord>,
    pub now: SystemTime,

    pub edit_hours: u32,
    pub edit_minutes: u32,
    pub edit_seconds: u32,

    pub catalog: Catalog,

    pub idle_minutes: u32,
    pub round_minutes: u32,
    pub round_direction: RoundDirection,
    pub color_mode: ColorMode,
    pub shortcuts: HashMap<ShortcutAction, KeyCombo>,
    pub hot_key_error: Option<String>,

    pub idle_prompt: Option<IdlePrompt>,
    idle_armed: bool,
    pub push_error: Option<String>,
    pub pull_error: Option<String>,
    pub persistence_error: Option<String>,
    pub state_recovery_blocked: bool,
    pub billing_notice: Option<String>,
    unsaved_entry_id: Option<i64>,
    pub pushing: bool,
    pub pushes_started: u64,
    pub pulling: bool,
    last_auto_pull_attempt: Option<SystemTime>,

    pub undo_message: Option<String>,
    undo_draft: Option<TimerDraft>,
    undo_index: usize,
    undo_was_current: bool,
    undo_expires: Option<SystemTime>,
}

impl AppEngine {
    pub fn load(dir: PathBuf, now: SystemTime, clock: &dyn LocalClock) -> Self {
        let secrets = Secrets::load(&dir);
        let (loaded, state_load_error) = match load_state(&dir, now, clock) {
            StateLoad::Loaded(s) => (Some(*s), None),
            StateLoad::Missing | StateLoad::CorruptBackedUp => (None, None),
            StateLoad::Failed(err) => (None, Some(err)),
        };
        let catalog = if secrets.is_logged_in() && secrets.catalog_ready() {
            load_catalog(&dir)
        } else {
            Catalog::default()
        };
        Self::from_parts(
            Some(dir),
            secrets,
            loaded,
            state_load_error,
            catalog,
            now,
            clock,
        )
    }

    pub fn from_parts(
        data_dir: Option<PathBuf>,
        secrets: Secrets,
        loaded: Option<PersistedState>,
        state_load_error: Option<String>,
        catalog: Catalog,
        now: SystemTime,
        clock: &dyn LocalClock,
    ) -> Self {
        let mut timers = loaded
            .as_ref()
            .map(|s| s.recents.clone())
            .unwrap_or_default();
        let current = loaded
            .as_ref()
            .map(|s| s.live.clone())
            .unwrap_or_else(|| TimerDraft::new(now, clock));
        let insert_idx = loaded
            .as_ref()
            .map_or(0, |s| s.current_index.min(timers.len()));
        let current_id = current.id.clone();
        timers.insert(insert_idx, current);
        // Pause any non-current timer that was somehow marked running on disk.
        for t in &mut timers {
            if t.id != current_id && t.is_running() {
                t.accumulated = t.elapsed(now);
                t.running_since = None;
            }
        }

        let mut shortcuts = HashMap::new();
        if let Some(s) = &loaded {
            if let Some(sc) = &s.panel_shortcut {
                shortcuts.insert(ShortcutAction::Panel, sc.clone());
            }
            if let Some(sc) = &s.toggle_shortcut {
                shortcuts.insert(ShortcutAction::Toggle, sc.clone());
            }
        }

        let state_recovery_blocked = state_load_error.is_some();
        let mut engine = Self {
            data_dir,
            secrets,
            timers,
            current_id,
            last_pushed: loaded.as_ref().and_then(|s| s.last_pushed.clone()),
            push_log: loaded
                .as_ref()
                .map(|s| s.push_log.clone())
                .unwrap_or_default(),
            now,
            edit_hours: 0,
            edit_minutes: 0,
            edit_seconds: 0,
            catalog,
            idle_minutes: loaded.as_ref().map_or(5, |s| s.idle_minutes),
            round_minutes: loaded.as_ref().map_or(0, |s| s.round_minutes),
            round_direction: loaded
                .as_ref()
                .map_or(RoundDirection::Nearest, |s| s.round_direction),
            color_mode: loaded.as_ref().map_or(ColorMode::System, |s| s.color_mode),
            shortcuts,
            hot_key_error: None,
            idle_prompt: None,
            idle_armed: true,
            push_error: None,
            pull_error: None,
            persistence_error: state_load_error,
            state_recovery_blocked,
            billing_notice: None,
            unsaved_entry_id: None,
            pushing: false,
            pushes_started: 0,
            pulling: false,
            last_auto_pull_attempt: None,
            undo_message: None,
            undo_draft: None,
            undo_index: 0,
            undo_was_current: false,
            undo_expires: None,
        };
        engine.sync_edit_from_live();
        engine
    }

    // MARK: Derived

    pub fn current_index(&self) -> usize {
        self.timers
            .iter()
            .position(|t| t.id == self.current_id)
            .unwrap_or(0)
    }

    pub fn live(&self) -> &TimerDraft {
        &self.timers[self.current_index()]
    }

    pub fn live_mut(&mut self) -> &mut TimerDraft {
        let idx = self.current_index();
        &mut self.timers[idx]
    }

    pub fn elapsed(&self) -> f64 {
        self.live().elapsed(self.now)
    }

    pub fn rounded_elapsed(&self) -> f64 {
        round_for_push(self.elapsed(), self.round_minutes, self.round_direction)
    }

    pub fn today(&self, clock: &dyn LocalClock) -> (f64, usize) {
        today_total(&self.push_log, clock.local_date(self.now), clock)
    }

    pub fn today_subtitle(&self, clock: &dyn LocalClock) -> String {
        let (secs, entries) = self.today(clock);
        today_summary(secs, entries)
    }

    pub fn can_undo(&self) -> bool {
        self.undo_draft.is_some()
    }

    pub fn logged_in(&self) -> bool {
        self.secrets.is_logged_in()
    }

    pub fn account_label(&self) -> &str {
        if self.logged_in() {
            self.secrets.business_name()
        } else {
            ""
        }
    }

    pub fn client_name(&self, client_id: Option<i64>) -> String {
        client_id
            .and_then(|id| self.catalog.clients.iter().find(|c| c.id == id))
            .map(|c| c.display_name())
            .unwrap_or_default()
    }

    pub fn project_name(&self, project_id: Option<i64>) -> String {
        project_id
            .and_then(|id| self.catalog.projects.iter().find(|p| p.id == id))
            .map(|p| p.title.clone())
            .unwrap_or_default()
    }

    pub fn service_name(&self, service_id: Option<i64>) -> String {
        service_id
            .and_then(|id| self.catalog.services.iter().find(|s| s.id == id))
            .map(|s| s.name.clone())
            .unwrap_or_default()
    }

    pub fn label_for(&self, d: &TimerDraft) -> String {
        if let Some(pid) = d.project_id
            && let Some(p) = self.catalog.projects.iter().find(|p| p.id == pid)
        {
            return p.title.clone();
        }
        if let Some(line) = d.note.lines().next().filter(|l| !l.is_empty()) {
            return line.chars().take(24).collect();
        }
        "New timer".to_owned()
    }

    pub fn pair_label_for(&self, d: &TimerDraft) -> Option<String> {
        let cid = d.client_id?;
        let pid = d.project_id?;
        let client = self.catalog.clients.iter().find(|c| c.id == cid)?;
        let project = self.catalog.projects.iter().find(|p| p.id == pid)?;
        Some(format!("{} › {}", client.display_name(), project.title))
    }

    pub fn selection_label_for(&self, d: &TimerDraft) -> String {
        if let Some(pair) = self.pair_label_for(d) {
            return pair;
        }
        if d.client_id.is_none() && d.project_id.is_none() {
            return String::new();
        }
        let cid = d
            .client_id
            .map_or_else(|| "none".to_owned(), |v| v.to_string());
        let pid = d
            .project_id
            .map_or_else(|| "none".to_owned(), |v| v.to_string());
        format!("Not in the last Pull · client {cid}, project {pid}")
    }

    pub fn status_info_lines(&self, clock: &dyn LocalClock) -> Vec<String> {
        let mut lines = Vec::new();
        let live = self.live();
        let client = self.client_name(live.client_id);
        let project = self.project_name(live.project_id);
        let place: Vec<&str> = [client.as_str(), project.as_str()]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect();
        if !place.is_empty() {
            lines.push(place.join(" › "));
        }
        let service = self.service_name(live.service_id);
        let note = live.note.trim();
        let detail: Vec<&str> = [service.as_str(), note]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect();
        if !detail.is_empty() {
            lines.push(detail.join(" · "));
        }
        let (secs, entries) = self.today(clock);
        lines.push(format!(
            "Today: {} pushed · {} {}",
            format_hm(secs),
            entries,
            if entries == 1 { "entry" } else { "entries" }
        ));
        lines
    }

    pub fn tray_tooltip(&self, clock: &dyn LocalClock) -> String {
        let state = if self.live().is_running() {
            "Running"
        } else {
            "Paused"
        };
        let mut lines = vec![format!(
            "Meantime — {} ({state})",
            format_hm(self.elapsed())
        )];
        lines.extend(self.status_info_lines(clock));
        lines.join("\n")
    }

    pub fn push_preview(&self) -> Option<(String, bool)> {
        if self.elapsed() < 1.0 {
            return None;
        }
        let rounded = self.rounded_elapsed();
        if self.round_minutes == 0 {
            if rounded < 1.0 {
                return Some(("Under 30s is too short to push".to_owned(), true));
            }
            return Some((
                format!("Pushes as {} · nearest minute", format_hm(rounded)),
                false,
            ));
        }
        let dir = match self.round_direction {
            RoundDirection::Nearest => "nearest",
            RoundDirection::Up => "up to",
            RoundDirection::Down => "down to",
        };
        let warn = rounded < 1.0;
        Some((
            format!(
                "Pushes as {} · {dir} {} min",
                format_hm(rounded),
                self.round_minutes
            ),
            warn,
        ))
    }

    pub fn catalog_summary(&self) -> String {
        let Some(pulled) = self.catalog.pulled_at else {
            return "Catalog not pulled yet — use Pull in the toolbar.".to_owned();
        };
        let when = relative_time(pulled, self.now);
        let c = self.catalog.clients.len();
        let p = self.catalog.projects.len();
        format!(
            "Catalog pulled {when} · {c} {}, {p} {}",
            if c == 1 { "client" } else { "clients" },
            if p == 1 { "project" } else { "projects" }
        )
    }

    pub fn round_caption(&self) -> &'static str {
        if self.round_minutes == 0 {
            return "Time is pushed to the nearest whole minute. Under 30 seconds cannot be submitted. The clock stays exact.";
        }
        match self.round_direction {
            RoundDirection::Nearest => {
                "Only the time sent to Freshbos is rounded — the clock on screen stays exact. Under half an increment rounds up to one so you never push zero."
            }
            RoundDirection::Up => {
                "Only the time sent to Freshbos is rounded — the clock on screen stays exact. Any time bills at least one increment."
            }
            RoundDirection::Down => {
                "Only the time sent to Freshbos is rounded — the clock on screen stays exact. Time under one increment pushes as zero and is refused."
            }
        }
    }

    // MARK: Persistence

    pub fn persist(&mut self) -> bool {
        if self.push_error.is_some() {
            self.push_error = None;
        }
        if self.pull_error.is_some() {
            self.pull_error = None;
        }
        if self.push_log.len() > 500 {
            let drain_count = self.push_log.len() - 500;
            self.push_log.drain(0..drain_count);
        }
        let Some(dir) = &self.data_dir else {
            return true;
        };
        if self.state_recovery_blocked {
            return false;
        }
        let state = PersistedState {
            live: self.live().clone(),
            recents: self
                .timers
                .iter()
                .filter(|t| t.id != self.current_id)
                .cloned()
                .collect(),
            last_pushed: self.last_pushed.clone(),
            idle_minutes: self.idle_minutes,
            round_minutes: self.round_minutes,
            round_direction: self.round_direction,
            push_log: self.push_log.clone(),
            current_index: self.current_index(),
            color_mode: self.color_mode,
            panel_shortcut: self.shortcuts.get(&ShortcutAction::Panel).cloned(),
            toggle_shortcut: self.shortcuts.get(&ShortcutAction::Toggle).cloned(),
        };
        match save_state(dir, &state) {
            Ok(()) => {
                self.persistence_error = None;
                self.unsaved_entry_id = None;
                true
            }
            Err(err) => {
                let prefix = self.unsaved_entry_id.map_or_else(String::new, |id| {
                    format!(
                        "Freshbos already saved entry {id}. Another push and quitting are blocked until saving succeeds. "
                    )
                });
                self.persistence_error = Some(format!(
                    "{prefix}Timer changes aren't saved. Keep Meantime open and retry saving. {err}"
                ));
                false
            }
        }
    }

    pub fn prepare_to_quit(&mut self) -> bool {
        if self.pushing {
            self.push_error = Some("Wait for the current submission before quitting.".into());
            return false;
        }
        if self.state_recovery_blocked {
            return true;
        }
        self.persist()
    }

    // MARK: Clock & Tick

    /// Returns `true` when the idle warning was just raised and the window should surface.
    pub fn on_tick(&mut self, date: SystemTime, idle_secs: f64, clock: &dyn LocalClock) -> bool {
        let day_changed = clock.local_date(self.now) != clock.local_date(date);
        if self.live().is_running() || day_changed {
            self.now = date;
        }
        if let Some(exp) = self.undo_expires
            && date > exp
        {
            if self.undo_message.is_some() {
                self.undo_message = None;
            } else if self.undo_draft.is_some() {
                self.undo_draft = None;
                self.undo_expires = None;
            }
        }
        if self.live().is_running() {
            return self.apply_idle_if_needed(date, idle_secs);
        }
        false
    }

    pub fn toggle(&mut self, now: SystemTime, clock: &dyn LocalClock) {
        if self.pushing || self.state_recovery_blocked {
            return;
        }
        if self.live().is_running() {
            self.pause(now);
        } else {
            self.play(now, clock);
        }
    }

    fn refresh_date_if_empty(&mut self, now: SystemTime, clock: &dyn LocalClock) {
        let live = self.live();
        if live.elapsed(now) < 1.0 && !timer_has_custom_date(live, clock) {
            let today = clock.local_date(now);
            self.live_mut().entry_date = today;
        }
    }

    pub fn play(&mut self, now: SystemTime, clock: &dyn LocalClock) {
        if self.pushing || self.state_recovery_blocked || self.live().is_running() {
            return;
        }
        self.refresh_date_if_empty(now, clock);
        self.live_mut().running_since = Some(now);
        self.now = now;
        self.idle_prompt = None;
        self.persist();
    }

    pub fn pause(&mut self, now: SystemTime) {
        if self.pushing {
            return;
        }
        let Some(start) = self.live().running_since else {
            return;
        };
        let added = crate::time::secs_between(start, now).max(0.0);
        let live = self.live_mut();
        live.accumulated += added;
        live.running_since = None;
        self.now = now;
        self.idle_prompt = None;
        self.sync_edit_from_live();
        self.persist();
    }

    pub fn sync_edit_from_live(&mut self) {
        let (h, m, s) = elapsed_parts(self.live().elapsed(self.now));
        self.edit_hours = h;
        self.edit_minutes = m;
        self.edit_seconds = s;
    }

    pub fn commit_edit(&mut self, now: SystemTime, clock: &dyn LocalClock) {
        if self.pushing || self.live().is_running() {
            return;
        }
        let Some(t) =
            crate::math::duration_from_parts(self.edit_hours, self.edit_minutes, self.edit_seconds)
        else {
            return;
        };
        if (self.live().accumulated - t).abs() < f64::EPSILON {
            return;
        }
        self.refresh_date_if_empty(now, clock);
        self.live_mut().accumulated = t;
        self.persist();
    }

    // MARK: Idle

    pub fn apply_idle_if_needed(&mut self, now: SystemTime, idle_secs: f64) -> bool {
        if self.pushing || !self.live().is_running() || self.idle_minutes == 0 {
            return false;
        }
        if idle_secs < 60.0 {
            self.idle_armed = true;
        }
        if self.idle_prompt.is_some()
            || !self.idle_armed
            || idle_secs < f64::from(self.idle_minutes * 60)
        {
            return false;
        }
        self.idle_armed = false;
        let at_last_input = try_add_secs(now, -idle_secs).unwrap_or(now);
        let elapsed_before_idle = self.live().elapsed(at_last_input);
        self.idle_prompt = Some(IdlePrompt {
            elapsed_before_idle,
            idle_minutes: (idle_secs / 60.0).trunc() as u32,
        });
        true
    }

    pub fn keep_idle_time(&mut self) {
        self.idle_prompt = None;
    }

    pub fn remove_idle_time(&mut self, now: SystemTime) {
        if self.pushing {
            return;
        }
        let Some(prompt) = self.idle_prompt.take() else {
            return;
        };
        let live = self.live_mut();
        live.accumulated = prompt.elapsed_before_idle;
        live.running_since = Some(now);
        self.now = now;
        self.persist();
    }

    // MARK: Timers list

    pub fn switch_to(
        &mut self,
        id: &str,
        and_start: bool,
        now: SystemTime,
        clock: &dyn LocalClock,
    ) {
        if self.pushing || id == self.current_id || !self.timers.iter().any(|t| t.id == id) {
            return;
        }
        if self.live().is_running() {
            self.pause(now);
        }
        let old = self.live().clone();
        self.current_id = id.to_owned();
        self.now = now;
        self.prune_blanks(clock);
        self.refresh_date_if_empty(now, clock);
        self.sync_edit_from_live();
        if and_start {
            self.play(now, clock);
            let label = self.label_for(self.live());
            self.flash(format!("Now timing {label}"), now);
        } else if old.elapsed(now) >= 1.0 {
            let new_label = self.label_for(self.live());
            let old_label = self.label_for(&old);
            self.flash(
                format!(
                    "Switched to {new_label} (paused) — {old_label} keeps {}",
                    format_hms(old.elapsed(now))
                ),
                now,
            );
        } else {
            let new_label = self.label_for(self.live());
            self.flash(format!("Switched to {new_label} (paused)"), now);
        }
        self.persist();
    }

    pub fn switch_to_next(&mut self, now: SystemTime, clock: &dyn LocalClock) {
        self.step_current(1, now, clock);
    }

    pub fn switch_to_previous(&mut self, now: SystemTime, clock: &dyn LocalClock) {
        self.step_current(-1, now, clock);
    }

    fn step_current(&mut self, delta: isize, now: SystemTime, clock: &dyn LocalClock) {
        if self.timers.len() <= 1 {
            return;
        }
        let len = self.timers.len() as isize;
        let idx = ((self.current_index() as isize + delta).rem_euclid(len)) as usize;
        let target_id = self.timers[idx].id.clone();
        self.switch_to(&target_id, false, now, clock);
    }

    pub fn new_timer(&mut self, now: SystemTime, clock: &dyn LocalClock) {
        if self.pushing || self.state_recovery_blocked {
            return;
        }
        let was_running = self.live().is_running();
        if was_running {
            self.pause(now);
        }
        let old = self.live().clone();
        let fresh = TimerDraft::new(now, clock);
        let fresh_id = fresh.id.clone();
        self.timers.insert(0, fresh);
        self.current_id = fresh_id;
        self.now = now;
        self.prune_blanks(clock);
        self.sync_edit_from_live();
        let msg = if old.elapsed(now) >= 1.0 {
            format!(
                "{} {} with {} — new timer ready",
                self.label_for(&old),
                if was_running { "paused" } else { "kept" },
                format_hms(old.elapsed(now))
            )
        } else if timer_configured(&old, clock) {
            format!(
                "{} kept in the list — new timer ready",
                self.label_for(&old)
            )
        } else {
            "New timer ready".to_owned()
        };
        self.flash(msg, now);
        self.persist();
    }

    pub fn reset_keeping_last_push(&mut self, now: SystemTime, clock: &dyn LocalClock) {
        if self.pushing {
            return;
        }
        if self.live().is_running() {
            self.pause(now);
        }
        let old = self.live().clone();
        let fresh = TimerDraft::fresh_from(self.last_pushed.as_ref().or(Some(&old)), now, clock);
        let fresh_id = fresh.id.clone();
        self.timers.insert(0, fresh);
        self.current_id = fresh_id;
        self.now = now;
        self.prune_blanks(clock);
        self.sync_edit_from_live();
        let old_label = self.label_for(&old);
        self.flash(
            format!("New timer from last push — {old_label} kept in the list"),
            now,
        );
        self.persist();
    }

    pub fn remove_timer(&mut self, id: &str, now: SystemTime, clock: &dyn LocalClock) {
        if self.pushing {
            return;
        }
        let Some(idx) = self.timers.iter().position(|t| t.id == id) else {
            return;
        };
        let is_current = id == self.current_id;
        if is_current && self.live().is_running() {
            self.pause(now);
        }
        let snap = self.timers[idx].clone();
        let t = snap.elapsed(now);
        if t >= 1.0 || timer_configured(&snap, clock) {
            let msg = if t >= 1.0 {
                format!("Deleted timer — {} was on the clock", format_hms(t))
            } else {
                format!("Deleted timer — {} setup", self.label_for(&snap))
            };
            self.undo_draft = Some(snap);
            self.undo_index = idx;
            self.undo_was_current = is_current;
            self.undo_message = Some(msg);
            self.undo_expires = try_add_secs(now, 10.0);
        }
        self.timers.remove(idx);
        if self.timers.is_empty() {
            let fallback = TimerDraft::fresh_from(self.last_pushed.as_ref(), now, clock);
            self.timers.push(fallback);
        }
        if is_current {
            let next_idx = idx.min(self.timers.len() - 1);
            self.current_id = self.timers[next_idx].id.clone();
            self.now = now;
            self.sync_edit_from_live();
        }
        self.persist();
    }

    pub fn undo(&mut self, now: SystemTime, clock: &dyn LocalClock) {
        if self.pushing {
            return;
        }
        let Some(stash) = self.undo_draft.take() else {
            return;
        };
        if self.undo_was_current && self.live().is_running() {
            self.pause(now);
        }
        let insert_idx = self.undo_index.min(self.timers.len());
        let stash_id = stash.id.clone();
        self.timers.insert(insert_idx, stash);
        if self.undo_was_current {
            self.current_id = stash_id;
            self.now = now;
            self.sync_edit_from_live();
        }
        self.prune_blanks(clock);
        self.dismiss_undo();
        self.persist();
    }

    pub fn dismiss_undo(&mut self) {
        self.undo_message = None;
        self.undo_draft = None;
        self.undo_expires = None;
    }

    pub fn flash(&mut self, message: String, now: SystemTime) {
        if self.can_undo() {
            return;
        }
        self.undo_draft = None;
        self.undo_message = Some(message);
        self.undo_expires = try_add_secs(now, 4.0);
    }

    fn prune_blanks(&mut self, clock: &dyn LocalClock) {
        let timers = std::mem::take(&mut self.timers);
        self.timers = timers_pruning_blanks(timers, &self.current_id, self.now, clock);
    }

    // MARK: Field mutations

    pub fn select_project_completion(&mut self, completion: &str) -> bool {
        let Some((cid, pid)) = project_pair_for_completion(completion, &self.catalog) else {
            return false;
        };
        if self.live().client_id == Some(cid) && self.live().project_id == Some(pid) {
            return true;
        }
        let live = self.live_mut();
        live.client_id = Some(cid);
        live.project_id = Some(pid);
        self.persist();
        true
    }

    pub fn set_client_project(&mut self, client_id: i64, project_id: i64) {
        if self.pushing {
            return;
        }
        if self.live().client_id == Some(client_id) && self.live().project_id == Some(project_id) {
            return;
        }
        let live = self.live_mut();
        live.client_id = Some(client_id);
        live.project_id = Some(project_id);
        self.persist();
    }

    pub fn set_service(&mut self, service_id: Option<i64>) {
        if self.pushing || self.live().service_id == service_id {
            return;
        }
        self.live_mut().service_id = service_id;
        self.persist();
    }

    pub fn set_billable(&mut self, billable: bool) {
        if self.pushing || self.live().billable == billable {
            return;
        }
        self.live_mut().billable = billable;
        self.persist();
    }

    pub fn set_entry_date(&mut self, date: CivilDate, today: CivilDate) {
        if self.pushing {
            return;
        }
        let clamped = if date > today { today } else { date };
        let live = self.live_mut();
        if live.entry_date == clamped && live.custom_entry_date == Some(true) {
            return;
        }
        live.entry_date = clamped;
        live.custom_entry_date = Some(true);
        self.persist();
    }

    pub fn set_note(&mut self, note: String) {
        if self.pushing || self.live().note == note {
            return;
        }
        self.live_mut().note = note;
        self.persist();
    }

    // MARK: Push / Pull / Connect

    pub fn can_push(&self, now: SystemTime, confirming_uncertain: bool) -> Option<String> {
        if self.pushing {
            return Some("A submission is already in progress.".into());
        }
        if let Some(err) = &self.persistence_error {
            return Some(err.clone());
        }
        if self.live().push_uncertain == Some(true) && !confirming_uncertain {
            return Some(
                FbError::SubmissionUncertain(
                    "Confirm that no entry was saved before trying again.".into(),
                )
                .to_string(),
            );
        }
        if !self.logged_in() {
            return Some("Connect to Freshbos in Settings.".into());
        }
        if !self.secrets.catalog_ready() {
            return Some("Pull clients and projects successfully before pushing.".into());
        }
        if self.live().elapsed(now) < 1.0 {
            return Some("Nothing to push.".into());
        }
        if self.live().client_id.is_none() {
            return Some("Pick a client.".into());
        }
        if self.live().project_id.is_none() {
            return Some("Pick a project.".into());
        }
        let duration = round_for_push(
            self.live().elapsed(now),
            self.round_minutes,
            self.round_direction,
        );
        if duration < 1.0 {
            return Some(if self.round_minutes == 0 {
                "Time is pushed in whole minutes. Keep at least 30 seconds before pushing.".into()
            } else {
                "Rounds down to 0:00 — nothing to push.".into()
            });
        }
        None
    }

    pub fn begin_push(
        &mut self,
        now: SystemTime,
        confirmed_uncertain: bool,
    ) -> Result<PushSubmission, String> {
        if let Some(why) = self.can_push(now, confirmed_uncertain) {
            self.push_error = Some(why.clone());
            return Err(why);
        }
        let (Some(base_url), Some(token)) = (
            self.secrets.server().map(str::to_owned),
            self.secrets.token().map(str::to_owned),
        ) else {
            let msg = FbError::NotLoggedIn.to_string();
            self.push_error = Some(msg.clone());
            return Err(msg);
        };
        let submitted_id = self.current_id.clone();
        let prior_uncertainty = self.live().push_uncertain;
        self.live_mut().push_uncertain = Some(true);
        if !self.persist() {
            self.live_mut().push_uncertain = prior_uncertainty;
            let err = self
                .persistence_error
                .clone()
                .unwrap_or_else(|| "Could not save state.".into());
            self.push_error = Some(err.clone());
            return Err(err);
        }
        self.pushing = true;
        self.pushes_started += 1;
        self.push_error = None;
        self.billing_notice = None;
        let mut draft_to_send = self.live().clone();
        let was_running = draft_to_send.is_running();
        let requested = round_for_push(
            draft_to_send.elapsed(now),
            self.round_minutes,
            self.round_direction,
        );
        draft_to_send.accumulated = requested;
        draft_to_send.running_since = None;
        Ok(PushSubmission {
            timer_id: submitted_id,
            pushed_at: now,
            was_running,
            draft_to_send,
            requested,
            base_url,
            token,
        })
    }

    pub fn finish_push_ok(
        &mut self,
        sub: PushSubmission,
        entry_id: i64,
        saved_seconds: f64,
        now: SystemTime,
        clock: &dyn LocalClock,
    ) {
        self.pushing = false;
        self.unsaved_entry_id = Some(entry_id);
        if let Some(t) = self.timers.iter_mut().find(|t| t.id == sub.timer_id) {
            t.push_uncertain = None;
        }
        let mut record = PushRecord {
            at: sub.pushed_at,
            seconds: saved_seconds,
            client_id: sub.draft_to_send.client_id,
            project_id: sub.draft_to_send.project_id,
            entry_id: Some(entry_id),
            requested: Some(sub.requested),
            service_id: sub.draft_to_send.service_id,
            note: Some(sub.draft_to_send.note.clone()),
            billable: Some(sub.draft_to_send.billable),
            entry_date: Some(sub.draft_to_send.entry_date),
            error: None,
        };
        if saved_seconds <= 0.0 {
            record.error = Some("saved zero minutes".into());
            self.push_log.push(record);
            if self.persist() {
                self.push_error =
                    Some("Freshbos saved zero minutes. Your time is still on the clock.".into());
            }
            return;
        }
        let mut last = sub.draft_to_send;
        last.accumulated = saved_seconds;
        last.push_uncertain = None;
        self.last_pushed = Some(last);
        self.push_log.push(record);
        if let Some(t) = self.timers.iter_mut().find(|t| t.id == sub.timer_id) {
            t.accumulated = 0.0;
            t.running_since = if sub.was_running {
                Some(sub.pushed_at)
            } else {
                None
            };
            t.entry_date = clock.local_date(now);
            t.custom_entry_date = Some(false);
        }
        self.now = now;
        self.idle_prompt = None;
        self.sync_edit_from_live();
        let saved_locally = self.persist();
        if (saved_seconds - sub.requested).abs() >= 1.0 {
            self.billing_notice = Some(format!(
                "Freshbos saved {}; requested {}.",
                format_hms(saved_seconds),
                format_hms(sub.requested)
            ));
        }
        if saved_locally {
            self.flash(
                format!(
                    "Pushed {}. {}",
                    format_hm(saved_seconds),
                    if sub.was_running {
                        "Timer keeps running."
                    } else {
                        "Timer reset to zero."
                    }
                ),
                now,
            );
        }
    }

    pub fn finish_push_err(&mut self, sub: PushSubmission, err: FbError) {
        self.pushing = false;
        let uncertain = matches!(err, FbError::SubmissionUncertain(_));
        if matches!(err, FbError::Unauthorized) && self.secrets.token() == Some(sub.token.as_str())
        {
            let _ = self.secrets.clear_token_keeping_server();
        }
        if !uncertain && let Some(t) = self.timers.iter_mut().find(|t| t.id == sub.timer_id) {
            t.push_uncertain = None;
        }
        let msg = err.to_string();
        self.push_log.push(PushRecord {
            at: sub.pushed_at,
            seconds: 0.0,
            client_id: sub.draft_to_send.client_id,
            project_id: sub.draft_to_send.project_id,
            entry_id: None,
            requested: Some(sub.requested),
            service_id: sub.draft_to_send.service_id,
            note: Some(sub.draft_to_send.note),
            billable: Some(sub.draft_to_send.billable),
            entry_date: Some(sub.draft_to_send.entry_date),
            error: Some(msg.clone()),
        });
        self.persist();
        self.push_error = Some(msg);
    }

    pub fn apply_connect_ok(
        &mut self,
        server: String,
        token: String,
        business_name: String,
    ) -> Result<(), String> {
        let previous = self.secrets.server().map(str::to_owned);
        self.last_auto_pull_attempt = None;
        self.secrets
            .set_connection(server.clone(), token, business_name)?;
        if previous.as_deref() != Some(server.as_str()) {
            let drop_picks = |d: &mut TimerDraft| {
                d.client_id = None;
                d.project_id = None;
                d.service_id = None;
            };
            for t in &mut self.timers {
                drop_picks(t);
            }
            if let Some(last) = &mut self.last_pushed {
                drop_picks(last);
            }
            if let Some(undo) = &mut self.undo_draft {
                drop_picks(undo);
            }
            for r in &mut self.push_log {
                r.client_id = None;
                r.project_id = None;
                r.service_id = None;
            }
            self.sync_edit_from_live();
            self.persist();
            self.catalog = Catalog::default();
            if let Some(dir) = &self.data_dir {
                let _ = save_catalog(dir, &self.catalog);
            }
        }
        Ok(())
    }

    pub fn apply_pull_ok(&mut self, catalog: Catalog) -> Result<(), String> {
        self.pulling = false;
        self.pull_error = None;
        self.last_auto_pull_attempt = None;
        if let Some(dir) = &self.data_dir {
            save_catalog(dir, &catalog).map_err(|e| format!("Couldn't save catalog: {e}"))?;
        }
        self.secrets.set_catalog_ready(true)?;
        self.catalog = catalog;
        Ok(())
    }

    pub fn apply_pull_err(&mut self, request_token: &str, err: FbError) {
        self.pulling = false;
        if matches!(err, FbError::Unauthorized) && self.secrets.token() == Some(request_token) {
            let _ = self.secrets.clear_token_keeping_server();
        }
        self.pull_error = Some(err.to_string());
    }

    pub fn catalog_is_stale(&self, now: SystemTime) -> bool {
        if !self.logged_in() || self.pulling {
            return false;
        }
        match self.catalog.pulled_at {
            None => true,
            Some(pulled) => crate::time::secs_between(pulled, now) >= 86_400.0,
        }
    }

    /// Automatic background pull cooldown: prevents repeated requests if Freshbos is unreachable
    /// or returning errors while the catalog is stale. Manual Pull bypasses this check.
    pub fn should_auto_pull(&self, now: SystemTime) -> bool {
        if !self.catalog_is_stale(now) {
            return false;
        }
        match self.last_auto_pull_attempt {
            None => true,
            Some(last) => {
                let dt = crate::time::secs_between(last, now);
                !(0.0..300.0).contains(&dt)
            }
        }
    }

    pub fn mark_auto_pull_attempted(&mut self, now: SystemTime) {
        self.last_auto_pull_attempt = Some(now);
    }

    pub fn log_out(&mut self) -> Result<(), String> {
        self.secrets.sign_out()?;
        self.catalog = Catalog::default();
        if let Some(dir) = &self.data_dir {
            let _ = save_catalog(dir, &self.catalog);
        }
        Ok(())
    }

    pub fn validate_shortcut_conflict(
        &self,
        action: ShortcutAction,
        combo: &KeyCombo,
    ) -> Result<(), String> {
        for (&other, existing) in &self.shortcuts {
            if other != action && existing.vk == combo.vk && existing.modifiers == combo.modifiers {
                return Err(format!(
                    "{} is already the shortcut for {}.",
                    combo.label,
                    other.title()
                ));
            }
        }
        Ok(())
    }

    pub fn set_shortcut(&mut self, action: ShortcutAction, combo: KeyCombo) {
        self.shortcuts.insert(action, combo);
        self.hot_key_error = None;
        self.persist();
    }

    pub fn clear_shortcut(&mut self, action: ShortcutAction) {
        self.shortcuts.remove(&action);
        self.hot_key_error = None;
        self.persist();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{FbClient, FbProject};
    use crate::secrets::AuthData;
    use crate::time::{FixedClock, parse_iso8601};

    const EST: FixedClock = FixedClock {
        offset_secs: -5 * 3600,
    };

    fn test_engine(now: SystemTime) -> AppEngine {
        let secrets = Secrets::in_memory(AuthData {
            server: Some("https://books.example.com".into()),
            token: Some("fbos_abc".into()),
            business_name: Some("Acme".into()),
            catalog_ready: true,
        });
        let catalog = Catalog {
            clients: vec![FbClient {
                id: 1,
                organization: Some("Northwind".into()),
                fname: None,
                lname: None,
                vis_state: None,
            }],
            projects: vec![FbProject {
                id: 10,
                title: "Site".into(),
                client_id: Some(1),
                complete: None,
                active: None,
            }],
            services: vec![],
            pulled_at: Some(now),
        };
        AppEngine::from_parts(None, secrets, None, None, catalog, now, &EST)
    }

    #[test]
    fn idle_time_removal_preserves_banked_time_and_keeps_running() {
        let t0 = parse_iso8601("2026-12-18T15:00:00Z").unwrap();
        let mut engine = test_engine(t0);
        engine.idle_minutes = 5;
        engine.live_mut().accumulated = 600.0; // 10 min already banked
        engine.play(t0, &EST);

        let t1 = try_add_secs(t0, 600.0).unwrap(); // 10 min running (total 20 min)
        assert!(
            engine.on_tick(t1, 360.0, &EST),
            "6 min idle crosses 5 min threshold"
        );
        let prompt = engine.idle_prompt.clone().unwrap();
        assert_eq!(prompt.idle_minutes, 6);
        assert!(
            (prompt.elapsed_before_idle - 840.0).abs() < 0.01,
            "10m banked + 4m active = 14m (840s)"
        );

        // Even if idle exceeds the current run length, banked time is preserved.
        engine.remove_idle_time(t1);
        assert!(engine.live().is_running());
        assert!((engine.elapsed() - 840.0).abs() < 0.01);
        assert!(engine.idle_prompt.is_none());

        // Idle longer than the current run cannot eat into previously banked time.
        let t2 = try_add_secs(t1, 120.0).unwrap();
        assert!(
            !engine.on_tick(t2, 360.0, &EST),
            "not re-armed until idle drops under 60s"
        );
        assert!(!engine.on_tick(t2, 10.0, &EST), "user activity re-arms");
        assert!(
            engine.on_tick(t2, 600.0, &EST),
            "10 min idle exceeds 2 min run"
        );
        let p2 = engine.idle_prompt.clone().unwrap();
        assert!(
            (p2.elapsed_before_idle - 840.0).abs() < 0.01,
            "banked 840s preserved"
        );
    }

    #[test]
    fn entry_date_clamps_future_and_refreshes_empty_timer_on_new_day() {
        let day1 = parse_iso8601("2026-12-18T15:00:00Z").unwrap(); // 2026-12-18 EST
        let day2 = parse_iso8601("2026-12-19T15:00:00Z").unwrap(); // 2026-12-19 EST
        let mut engine = test_engine(day1);
        let d1 = CivilDate::new(2026, 12, 18).unwrap();
        let d2 = CivilDate::new(2026, 12, 19).unwrap();
        let future = CivilDate::new(2026, 12, 25).unwrap();

        // Empty automatic timer updates to day2 when played on day2.
        engine.play(day2, &EST);
        assert_eq!(engine.live().entry_date, d2);
        engine.pause(day2);

        // Future dates are clamped to today.
        engine.set_entry_date(future, d2);
        assert_eq!(engine.live().entry_date, d2);

        // Backdated custom date is preserved when played.
        engine.set_entry_date(d1, d2);
        engine.play(day2, &EST);
        assert_eq!(engine.live().entry_date, d1);
    }

    #[test]
    fn push_resets_running_timer_keeping_wait_time_and_updates_today() {
        let t0 = parse_iso8601("2026-12-18T15:00:00Z").unwrap();
        let mut engine = test_engine(t0);
        engine.round_minutes = 15;
        engine.round_direction = RoundDirection::Nearest;
        engine.set_client_project(1, 10);
        engine.live_mut().accumulated = 600.0;
        engine.play(t0, &EST);

        let t_submit = try_add_secs(t0, 60.0).unwrap(); // 11 min -> rounds to 15 min (900s)
        let sub = engine.begin_push(t_submit, false).unwrap();
        assert_eq!(sub.requested, 900.0);
        assert_eq!(engine.live().push_uncertain, Some(true));

        let t_done = try_add_secs(t_submit, 3.0).unwrap(); // 3s HTTP wait
        engine.finish_push_ok(sub, 77, 900.0, t_done, &EST);
        assert!(engine.live().is_running());
        assert!(
            (engine.elapsed() - 3.0).abs() < 0.01,
            "HTTP wait time retained"
        );
        assert_eq!(engine.today(&EST), (900.0, 1));
        assert!(engine.live().push_uncertain.is_none());
    }

    #[test]
    fn uncertain_push_persists_until_confirmed() {
        let t0 = parse_iso8601("2026-12-18T15:00:00Z").unwrap();
        let mut engine = test_engine(t0);
        engine.set_client_project(1, 10);
        engine.live_mut().accumulated = 300.0;
        let sub = engine.begin_push(t0, false).unwrap();
        engine.finish_push_err(sub, FbError::SubmissionUncertain("timeout".into()));
        assert_eq!(engine.live().push_uncertain, Some(true));
        assert!(engine.can_push(t0, false).is_some());
        assert!(engine.can_push(t0, true).is_none());
    }

    #[test]
    fn switching_freshbos_server_drops_ids_but_keeps_time_and_notes() {
        let t0 = parse_iso8601("2026-12-18T15:00:00Z").unwrap();
        let mut engine = test_engine(t0);
        engine.set_client_project(1, 10);
        engine.live_mut().accumulated = 120.0;
        engine.set_note("Keep this note".into());
        engine
            .apply_connect_ok(
                "https://other.example.com".into(),
                "fbos_new".into(),
                "Other".into(),
            )
            .unwrap();
        assert_eq!(engine.live().client_id, None);
        assert_eq!(engine.live().project_id, None);
        assert_eq!(engine.live().accumulated, 120.0);
        assert_eq!(engine.live().note, "Keep this note");
    }

    #[test]
    fn failed_auto_pull_backs_off_and_preserves_error() {
        let t0 = parse_iso8601("2026-12-18T15:00:00Z").unwrap();
        let mut engine = test_engine(t0);
        engine.catalog.pulled_at = None;
        assert!(engine.should_auto_pull(t0));

        engine.mark_auto_pull_attempted(t0);
        engine.pulling = true;
        engine.apply_pull_err("fbos_test", FbError::Message("Freshbos 500: down".into()));
        assert_eq!(engine.pull_error.as_deref(), Some("Freshbos 500: down"));

        // Subsequent checks within 5 minutes do not re-trigger auto-pull.
        let t1 = try_add_secs(t0, 1.0).unwrap();
        let t2 = try_add_secs(t0, 299.0).unwrap();
        assert!(!engine.should_auto_pull(t1));
        assert!(!engine.should_auto_pull(t2));
        assert_eq!(engine.pull_error.as_deref(), Some("Freshbos 500: down"));

        // After 5 minutes, auto-pull is allowed again.
        let t3 = try_add_secs(t0, 300.0).unwrap();
        assert!(engine.should_auto_pull(t3));
    }

    #[test]
    fn stale_401_does_not_clear_newer_token() {
        let t0 = parse_iso8601("2026-12-18T15:00:00Z").unwrap();
        let mut engine = test_engine(t0);
        engine
            .apply_connect_ok(
                "https://books.example.com".into(),
                "fbos_newer".into(),
                "Acme".into(),
            )
            .unwrap();
        engine.apply_pull_err("fbos_older", FbError::Unauthorized);
        assert_eq!(engine.secrets.token(), Some("fbos_newer"));
        engine.apply_pull_err("fbos_newer", FbError::Unauthorized);
        assert_eq!(engine.secrets.token(), None);
    }
}
