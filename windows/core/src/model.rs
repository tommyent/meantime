//! Core data types shared across Meantime's engine, Freshbos client, storage, and UI.

use crate::json::{Json, obj};
use crate::time::{CivilDate, LocalClock, iso8601_utc, parse_iso8601, secs_between};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

pub fn new_timer_id() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos() as u64);
    let seq = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    let pid = u64::from(std::process::id());
    format!("{nanos:016x}-{pid:08x}-{seq:08x}")
}

#[derive(Clone, Debug, PartialEq)]
pub struct TimerDraft {
    pub id: String,
    pub created_at: SystemTime,
    pub entry_date: CivilDate,
    /// `None` means infer from `entry_date != local_date(created_at)` (matches Mac migration behavior).
    pub custom_entry_date: Option<bool>,
    pub accumulated: f64,
    pub running_since: Option<SystemTime>,
    pub client_id: Option<i64>,
    pub project_id: Option<i64>,
    pub service_id: Option<i64>,
    pub note: String,
    pub billable: bool,
    /// Persisted before POST; cleared only on a definite outcome.
    pub push_uncertain: Option<bool>,
}

impl TimerDraft {
    pub fn new(now: SystemTime, clock: &dyn LocalClock) -> Self {
        Self {
            id: new_timer_id(),
            created_at: now,
            entry_date: clock.local_date(now),
            custom_entry_date: Some(false),
            accumulated: 0.0,
            running_since: None,
            client_id: None,
            project_id: None,
            service_id: None,
            note: String::new(),
            billable: true,
            push_uncertain: None,
        }
    }

    pub fn fresh_from(last: Option<&TimerDraft>, now: SystemTime, clock: &dyn LocalClock) -> Self {
        let mut d = Self::new(now, clock);
        if let Some(last) = last {
            d.client_id = last.client_id;
            d.project_id = last.project_id;
            d.service_id = last.service_id;
            d.note = last.note.clone();
            d.billable = last.billable;
        }
        d
    }

    pub fn is_running(&self) -> bool {
        self.running_since.is_some()
    }

    pub fn elapsed(&self, now: SystemTime) -> f64 {
        let running = self
            .running_since
            .map_or(0.0, |since| secs_between(since, now).max(0.0));
        (self.accumulated + running).max(0.0)
    }

    pub fn to_json(&self) -> Json {
        let mut j = obj([
            ("id", self.id.clone().into()),
            ("createdAt", iso8601_utc(self.created_at).into()),
            ("entryDate", self.entry_date.format_iso().into()),
            ("accumulated", self.accumulated.into()),
            ("note", self.note.clone().into()),
            ("billable", self.billable.into()),
        ]);
        if let Some(custom) = self.custom_entry_date {
            j.set("customEntryDate", custom.into());
        }
        if let Some(since) = self.running_since {
            j.set("runningSince", iso8601_utc(since).into());
        }
        if let Some(cid) = self.client_id {
            j.set("clientId", cid.into());
        }
        if let Some(pid) = self.project_id {
            j.set("projectId", pid.into());
        }
        if let Some(sid) = self.service_id {
            j.set("serviceId", sid.into());
        }
        if let Some(uncertain) = self.push_uncertain {
            j.set("pushUncertain", uncertain.into());
        }
        j
    }

    pub fn from_json(j: &Json, now: SystemTime, clock: &dyn LocalClock) -> Option<Self> {
        let id = j.get("id").as_str()?.to_owned();
        let created_at = j
            .get("createdAt")
            .as_str()
            .and_then(parse_iso8601)
            .unwrap_or(now);
        let entry_date = j
            .get("entryDate")
            .as_str()
            .and_then(|s| {
                CivilDate::parse_iso(s).or_else(|| parse_iso8601(s).map(|t| clock.local_date(t)))
            })
            .unwrap_or_else(|| clock.local_date(created_at));
        let accumulated = j
            .get("accumulated")
            .as_f64()
            .filter(|n| n.is_finite() && *n >= 0.0)
            .unwrap_or(0.0);
        let running_since = j.get("runningSince").as_str().and_then(parse_iso8601);
        Some(Self {
            id,
            created_at,
            entry_date,
            custom_entry_date: j.get("customEntryDate").as_bool(),
            accumulated,
            running_since,
            client_id: j.get("clientId").as_i64(),
            project_id: j.get("projectId").as_i64(),
            service_id: j.get("serviceId").as_i64(),
            note: j.get("note").as_str().unwrap_or("").to_owned(),
            billable: j.get("billable").as_bool().unwrap_or(true),
            push_uncertain: j.get("pushUncertain").as_bool(),
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FbClient {
    pub id: i64,
    pub organization: Option<String>,
    pub fname: Option<String>,
    pub lname: Option<String>,
    pub vis_state: Option<i64>,
}

impl FbClient {
    pub fn display_name(&self) -> String {
        if let Some(org) = &self.organization {
            let trimmed = org.trim();
            if !trimmed.is_empty() {
                return trimmed.to_owned();
            }
        }
        let parts: Vec<&str> = [self.fname.as_deref(), self.lname.as_deref()]
            .into_iter()
            .flatten()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect();
        parts.join(" ")
    }

    pub fn to_json(&self) -> Json {
        let mut j = obj([("id", self.id.into())]);
        if let Some(v) = &self.organization {
            j.set("organization", v.clone().into());
        }
        if let Some(v) = &self.fname {
            j.set("fname", v.clone().into());
        }
        if let Some(v) = &self.lname {
            j.set("lname", v.clone().into());
        }
        if let Some(v) = self.vis_state {
            j.set("visState", v.into());
        }
        j
    }

    pub fn from_json(j: &Json) -> Option<Self> {
        Some(Self {
            id: j.get("id").as_i64()?,
            organization: j.get("organization").as_str().map(str::to_owned),
            fname: j.get("fname").as_str().map(str::to_owned),
            lname: j.get("lname").as_str().map(str::to_owned),
            vis_state: j.get("visState").as_i64(),
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FbProject {
    pub id: i64,
    pub title: String,
    pub client_id: Option<i64>,
    pub complete: Option<bool>,
    pub active: Option<bool>,
}

impl FbProject {
    pub fn to_json(&self) -> Json {
        let mut j = obj([("id", self.id.into()), ("title", self.title.clone().into())]);
        if let Some(v) = self.client_id {
            j.set("clientId", v.into());
        }
        if let Some(v) = self.complete {
            j.set("complete", v.into());
        }
        if let Some(v) = self.active {
            j.set("active", v.into());
        }
        j
    }

    pub fn from_json(j: &Json) -> Option<Self> {
        Some(Self {
            id: j.get("id").as_i64()?,
            title: j.get("title").as_str()?.to_owned(),
            client_id: j.get("clientId").as_i64(),
            complete: j.get("complete").as_bool(),
            active: j.get("active").as_bool(),
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FbService {
    pub id: i64,
    pub name: String,
    pub vis_state: Option<i64>,
}

impl FbService {
    pub fn to_json(&self) -> Json {
        let mut j = obj([("id", self.id.into()), ("name", self.name.clone().into())]);
        if let Some(v) = self.vis_state {
            j.set("visState", v.into());
        }
        j
    }

    pub fn from_json(j: &Json) -> Option<Self> {
        Some(Self {
            id: j.get("id").as_i64()?,
            name: j.get("name").as_str()?.to_owned(),
            vis_state: j.get("visState").as_i64(),
        })
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Catalog {
    pub clients: Vec<FbClient>,
    pub projects: Vec<FbProject>,
    pub services: Vec<FbService>,
    pub pulled_at: Option<SystemTime>,
}

impl Catalog {
    pub fn to_json(&self) -> Json {
        let mut j = obj([
            (
                "clients",
                Json::Array(self.clients.iter().map(FbClient::to_json).collect()),
            ),
            (
                "projects",
                Json::Array(self.projects.iter().map(FbProject::to_json).collect()),
            ),
            (
                "services",
                Json::Array(self.services.iter().map(FbService::to_json).collect()),
            ),
        ]);
        if let Some(t) = self.pulled_at {
            j.set("pulledAt", iso8601_utc(t).into());
        }
        j
    }

    pub fn from_json(j: &Json) -> Self {
        Self {
            clients: j
                .get("clients")
                .items()
                .iter()
                .filter_map(FbClient::from_json)
                .collect(),
            projects: j
                .get("projects")
                .items()
                .iter()
                .filter_map(FbProject::from_json)
                .collect(),
            services: j
                .get("services")
                .items()
                .iter()
                .filter_map(FbService::from_json)
                .collect(),
            pulled_at: j.get("pulledAt").as_str().and_then(parse_iso8601),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct PushRecord {
    pub at: SystemTime,
    pub seconds: f64,
    pub client_id: Option<i64>,
    pub project_id: Option<i64>,
    pub entry_id: Option<i64>,
    pub requested: Option<f64>,
    pub service_id: Option<i64>,
    pub note: Option<String>,
    pub billable: Option<bool>,
    pub entry_date: Option<CivilDate>,
    pub error: Option<String>,
}

impl PushRecord {
    pub fn to_json(&self) -> Json {
        let mut j = obj([
            ("at", iso8601_utc(self.at).into()),
            ("seconds", self.seconds.into()),
        ]);
        if let Some(v) = self.client_id {
            j.set("clientId", v.into());
        }
        if let Some(v) = self.project_id {
            j.set("projectId", v.into());
        }
        if let Some(v) = self.entry_id {
            j.set("entryId", v.into());
        }
        if let Some(v) = self.requested {
            j.set("requested", v.into());
        }
        if let Some(v) = self.service_id {
            j.set("serviceId", v.into());
        }
        if let Some(v) = &self.note {
            j.set("note", v.clone().into());
        }
        if let Some(v) = self.billable {
            j.set("billable", v.into());
        }
        if let Some(v) = self.entry_date {
            j.set("entryDate", v.format_iso().into());
        }
        if let Some(v) = &self.error {
            j.set("error", v.clone().into());
        }
        j
    }

    pub fn from_json(j: &Json) -> Option<Self> {
        Some(Self {
            at: j.get("at").as_str().and_then(parse_iso8601)?,
            seconds: j.get("seconds").as_f64().unwrap_or(0.0),
            client_id: j.get("clientId").as_i64(),
            project_id: j.get("projectId").as_i64(),
            entry_id: j.get("entryId").as_i64(),
            requested: j.get("requested").as_f64(),
            service_id: j.get("serviceId").as_i64(),
            note: j.get("note").as_str().map(str::to_owned),
            billable: j.get("billable").as_bool(),
            entry_date: j.get("entryDate").as_str().and_then(CivilDate::parse_iso),
            error: j.get("error").as_str().map(str::to_owned),
        })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RoundDirection {
    #[default]
    Nearest,
    Up,
    Down,
}

impl RoundDirection {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Nearest => "nearest",
            Self::Up => "up",
            Self::Down => "down",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "nearest" => Some(Self::Nearest),
            "up" => Some(Self::Up),
            "down" => Some(Self::Down),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ColorMode {
    #[default]
    System,
    Light,
    Dark,
}

impl ColorMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "system" => Some(Self::System),
            "light" => Some(Self::Light),
            "dark" => Some(Self::Dark),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ShortcutAction {
    Panel,
    Toggle,
}

impl ShortcutAction {
    pub const ALL: [Self; 2] = [Self::Panel, Self::Toggle];

    pub fn title(self) -> &'static str {
        match self {
            Self::Panel => "Open timer panel",
            Self::Toggle => "Start or pause timer",
        }
    }

    pub fn hotkey_id(self) -> i32 {
        match self {
            Self::Panel => 1,
            Self::Toggle => 2,
        }
    }
}

/// Platform-neutral global shortcut stored in Windows Win32 modifier/VK form.
/// Modifiers use Win32 RegisterHotKey bits: ALT=1, CTRL=2, SHIFT=4, WIN=8.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyCombo {
    pub vk: u32,
    pub modifiers: u32,
    pub label: String,
}

impl KeyCombo {
    pub const MOD_ALT: u32 = 0x0001;
    pub const MOD_CONTROL: u32 = 0x0002;
    pub const MOD_SHIFT: u32 = 0x0004;
    pub const MOD_WIN: u32 = 0x0008;

    /// Requires at least Ctrl, Alt, or Win so plain typing can never become a global shortcut.
    pub fn has_required_modifier(modifiers: u32) -> bool {
        modifiers & (Self::MOD_ALT | Self::MOD_CONTROL | Self::MOD_WIN) != 0
    }

    pub fn format_label(modifiers: u32, key_name: &str) -> String {
        let mut parts = Vec::new();
        if modifiers & Self::MOD_CONTROL != 0 {
            parts.push("Ctrl");
        }
        if modifiers & Self::MOD_ALT != 0 {
            parts.push("Alt");
        }
        if modifiers & Self::MOD_SHIFT != 0 {
            parts.push("Shift");
        }
        if modifiers & Self::MOD_WIN != 0 {
            parts.push("Win");
        }
        parts.push(key_name);
        parts.join("+")
    }

    pub fn to_json(&self) -> Json {
        obj([
            ("vk", self.vk.into()),
            ("modifiers", self.modifiers.into()),
            ("label", self.label.clone().into()),
        ])
    }

    pub fn from_json(j: &Json) -> Option<Self> {
        let vk = j.get("vk").as_u32()?;
        let modifiers = j.get("modifiers").as_u32()?;
        if vk == 0 || !Self::has_required_modifier(modifiers) {
            return None;
        }
        let label = j
            .get("label")
            .as_str()
            .filter(|s| !s.is_empty())?
            .to_owned();
        Some(Self {
            vk,
            modifiers,
            label,
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct IdlePrompt {
    pub elapsed_before_idle: f64,
    pub idle_minutes: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectCompletion {
    pub client_id: i64,
    pub project_id: i64,
    pub label: String,
    pub completion: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PersistedState {
    pub live: TimerDraft,
    pub recents: Vec<TimerDraft>,
    pub last_pushed: Option<TimerDraft>,
    pub idle_minutes: u32,
    pub round_minutes: u32,
    pub round_direction: RoundDirection,
    pub push_log: Vec<PushRecord>,
    pub current_index: usize,
    pub color_mode: ColorMode,
    pub panel_shortcut: Option<KeyCombo>,
    pub toggle_shortcut: Option<KeyCombo>,
}

impl PersistedState {
    pub fn to_json(&self) -> Json {
        let mut j = obj([
            ("live", self.live.to_json()),
            (
                "recents",
                Json::Array(self.recents.iter().map(TimerDraft::to_json).collect()),
            ),
            ("idleMinutes", self.idle_minutes.into()),
            ("roundMinutes", self.round_minutes.into()),
            ("roundDirection", self.round_direction.as_str().into()),
            (
                "pushLog",
                Json::Array(self.push_log.iter().map(PushRecord::to_json).collect()),
            ),
            ("currentIndex", self.current_index.into()),
            ("colorMode", self.color_mode.as_str().into()),
        ]);
        if let Some(last) = &self.last_pushed {
            j.set("lastPushed", last.to_json());
        }
        if let Some(sc) = &self.panel_shortcut {
            j.set("panelShortcut", sc.to_json());
        }
        if let Some(sc) = &self.toggle_shortcut {
            j.set("toggleShortcut", sc.to_json());
        }
        j
    }

    pub fn from_json(j: &Json, now: SystemTime, clock: &dyn LocalClock) -> Option<Self> {
        let live = TimerDraft::from_json(j.get("live"), now, clock)?;
        let recents = j
            .get("recents")
            .items()
            .iter()
            .filter_map(|v| TimerDraft::from_json(v, now, clock))
            .collect();
        let last_pushed = TimerDraft::from_json(j.get("lastPushed"), now, clock);
        let idle_minutes = j.get("idleMinutes").as_u32().unwrap_or(5).min(60);
        let raw_round = j.get("roundMinutes").as_u32().unwrap_or(0);
        let round_minutes = if matches!(raw_round, 0 | 15 | 30) {
            raw_round
        } else {
            0
        };
        let round_direction = j
            .get("roundDirection")
            .as_str()
            .and_then(RoundDirection::parse)
            .unwrap_or_default();
        let push_log = j
            .get("pushLog")
            .items()
            .iter()
            .filter_map(PushRecord::from_json)
            .collect();
        let current_index = j.get("currentIndex").as_u32().unwrap_or(0) as usize;
        let color_mode = j
            .get("colorMode")
            .as_str()
            .and_then(ColorMode::parse)
            .unwrap_or_default();
        let panel_shortcut = KeyCombo::from_json(j.get("panelShortcut"));
        let toggle_shortcut = KeyCombo::from_json(j.get("toggleShortcut"));
        Some(Self {
            live,
            recents,
            last_pushed,
            idle_minutes,
            round_minutes,
            round_direction,
            push_log,
            current_index,
            color_mode,
            panel_shortcut,
            toggle_shortcut,
        })
    }
}
