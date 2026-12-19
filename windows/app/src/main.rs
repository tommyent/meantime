#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod palette;
mod panel;
mod platform;
mod preview;
mod settings;
#[cfg(windows)]
mod system_font;
#[cfg(windows)]
mod theme;
mod widgets;

use eframe::egui::{
    self, Rect, ThemePreference, ViewportCommand as Cmd, ViewportId as Id, pos2, vec2,
};
use meantime_core::engine::PushSubmission;
use meantime_core::freshbos::{FbError, FreshbosClient};
use meantime_core::stub::stub_catalog;
use meantime_core::{
    AppEngine, Catalog, ColorMode, IdlePrompt, RunningGuard, ShortcutAction, SystemClock,
    UreqClient, data_dir,
};
use palette::Palette;
use panel::{Presentation, TimerViewState, ViewAction};
use preview::{PreviewCommand, PreviewView};
use settings::{SettingsAction, SettingsState};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant, SystemTime};
use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

const APP_ICON: &[u8] = include_bytes!("../assets/meantime-icon.png");
const TRAY_ICON: &[u8] = include_bytes!("../assets/meantime-tray.png");
const WINDOW_TITLE: &str = "Meantime";
const PANEL_TITLE: &str = "Meantime Panel";
const SETTINGS_TITLE: &str = "Meantime Settings";
const WINDOW_SIZE: egui::Vec2 = vec2(480.0, 580.0);
const WINDOW_MIN: egui::Vec2 = vec2(440.0, 500.0);
const PANEL_SIZE: egui::Vec2 = vec2(460.0, 560.0);
const SETTINGS_SIZE: egui::Vec2 = vec2(500.0, 580.0);
const SETTINGS_MIN: egui::Vec2 = vec2(420.0, 420.0);

fn panel_id() -> Id {
    Id::from_hash_of("meantime_panel")
}

fn settings_id() -> Id {
    Id::from_hash_of("meantime_settings")
}

fn wake_root(ctx: &egui::Context) {
    ctx.send_viewport_cmd_to(Id::ROOT, Cmd::RequestPaintWhileHidden);
    ctx.request_repaint_of(Id::ROOT);
}

fn theme_preference(mode: ColorMode) -> ThemePreference {
    match mode {
        ColorMode::System => ThemePreference::System,
        ColorMode::Light => ThemePreference::Light,
        ColorMode::Dark => ThemePreference::Dark,
    }
}

fn build_tray_icon(
    light_taskbar: bool,
    running: bool,
) -> Result<tray_icon::Icon, tray_icon::BadIcon> {
    let mut ico = eframe::icon_data::from_png_bytes(TRAY_ICON).expect("bundled tray icon");
    let ink = palette::tray_ink(light_taskbar);
    for pixel in ico.rgba.as_chunks_mut::<4>().0 {
        pixel[0] = ink;
        pixel[1] = ink;
        pixel[2] = ink;
    }
    if running {
        // Draw a crisp green active indicator dot at the bottom-right corner.
        let w = ico.width as i32;
        let h = ico.height as i32;
        let cx = w as f32 * 0.78;
        let cy = h as f32 * 0.78;
        let r = w as f32 * 0.19;
        for y in 0..h {
            for x in 0..w {
                let d = ((x as f32 - cx).powi(2) + (y as f32 - cy).powi(2)).sqrt();
                if d <= r {
                    let idx = ((y * w + x) * 4) as usize;
                    ico.rgba[idx..idx + 4].copy_from_slice(&palette::TRAY_RUNNING_DOT);
                }
            }
        }
    }
    tray_icon::Icon::from_rgba(ico.rgba, ico.width, ico.height)
}

fn tray_menu_lines(info_lines: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for raw in info_lines {
        for part in raw.lines() {
            let trimmed = part.trim();
            if !trimmed.is_empty() {
                out.push(trimmed.replace('&', "&&"));
            }
        }
    }
    out
}

fn build_tray_menu(
    running: bool,
    pushing: bool,
    info_lines: &[String],
) -> Result<Menu, tray_icon::menu::Error> {
    let menu = Menu::new();
    let toggle = MenuItem::with_id(
        "toggle",
        if running {
            "Pause timer"
        } else {
            "Start timer"
        },
        !pushing,
        None,
    );
    menu.append(&toggle)?;
    menu.append(&PredefinedMenuItem::separator())?;
    for line in tray_menu_lines(info_lines) {
        let info = MenuItem::new(line, false, None);
        menu.append(&info)?;
    }
    menu.append(&PredefinedMenuItem::separator())?;
    menu.append(&MenuItem::with_id("open", "Open Meantime", true, None))?;
    menu.append(&PredefinedMenuItem::separator())?;
    menu.append(&MenuItem::with_id("quit", "Quit Meantime", true, None))?;
    Ok(menu)
}

enum AppEvent {
    TrayTogglePanel(Option<Rect>),
    TrayToggleTimer,
    OpenWindow,
    Quit,
    #[cfg_attr(not(windows), allow(dead_code))]
    HotKey(ShortcutAction),
    #[cfg_attr(not(windows), allow(dead_code))]
    ThemeChanged,
    Preview(PreviewCommand),
    ConnectDone(Result<(String, String, String), FbError>),
    PullDone(String, Result<Catalog, FbError>),
    PushDone(Box<PushSubmission>, Result<(i64, f64), FbError>),
}

enum NetRequest {
    Connect { server: String, token: String },
    Pull { base_url: String, token: String },
    Push(Box<PushSubmission>),
}

fn spawn_net_worker(
    stub_mode: bool,
    rx: mpsc::Receiver<NetRequest>,
    tx: mpsc::Sender<AppEvent>,
    ctx: egui::Context,
) {
    std::thread::spawn(move || {
        let client = FreshbosClient::new(Arc::new(UreqClient::new()));
        let mut stub_entry_id = 500i64;
        for req in rx {
            match req {
                NetRequest::Connect { server, token } => {
                    let res = if stub_mode {
                        std::thread::sleep(Duration::from_millis(200));
                        let Some(origin) = meantime_core::freshbos::server_url(&server) else {
                            let _ = tx.send(AppEvent::ConnectDone(Err(FbError::Message(
                                "Enter your Freshbos address, like https://books.example.com."
                                    .into(),
                            ))));
                            wake_root(&ctx);
                            continue;
                        };
                        let tok = meantime_core::freshbos::scrub(&token);
                        if !tok.starts_with("fbos_") {
                            let _ = tx.send(AppEvent::ConnectDone(Err(FbError::Message(
                                "Paste a personal access token from Freshbos. It starts with fbos_.".into(),
                            ))));
                            wake_root(&ctx);
                            continue;
                        }
                        Ok((origin, tok, "Northwind Studio".to_owned()))
                    } else {
                        client.connect(&server, &token)
                    };
                    let _ = tx.send(AppEvent::ConnectDone(res));
                    wake_root(&ctx);
                }
                NetRequest::Pull { base_url, token } => {
                    let res = if stub_mode {
                        std::thread::sleep(Duration::from_millis(200));
                        Ok(stub_catalog(SystemTime::now()))
                    } else {
                        client.pull_catalog(&base_url, &token, SystemTime::now())
                    };
                    let _ = tx.send(AppEvent::PullDone(token, res));
                    wake_root(&ctx);
                }
                NetRequest::Push(sub) => {
                    let res = if stub_mode {
                        std::thread::sleep(Duration::from_millis(250));
                        stub_entry_id += 1;
                        Ok((stub_entry_id, sub.requested))
                    } else {
                        let clock = SystemClock;
                        client.push(
                            &sub.base_url,
                            &sub.token,
                            &sub.draft_to_send,
                            sub.pushed_at,
                            &clock,
                        )
                    };
                    let _ = tx.send(AppEvent::PushDone(sub, res));
                    wake_root(&ctx);
                }
            }
        }
    });
}

fn popup_origin(icon: Rect, size: egui::Vec2, area: Rect) -> egui::Pos2 {
    let above = icon.top() - area.top();
    let below = area.bottom() - icon.bottom();
    let y = if below >= size.y || below >= above {
        icon.bottom() + 4.0
    } else {
        icon.top() - size.y - 4.0
    };
    let mut x = icon.center().x - size.x / 2.0;
    if icon.center().x <= area.left() {
        x = icon.right() + 4.0;
    } else if icon.center().x >= area.right() {
        x = icon.left() - size.x - 4.0;
    }
    let min_x = area.left() + 6.0;
    let max_x = (area.right() - size.x - 6.0).max(min_x);
    let min_y = area.top() + 6.0;
    let max_y = (area.bottom() - size.y - 6.0).max(min_y);
    pos2(x.clamp(min_x, max_x), y.clamp(min_y, max_y))
}

fn monitor_at(screens: &[Rect], pt: egui::Pos2) -> Option<Rect> {
    screens
        .iter()
        .copied()
        .find(|r| r.contains(pt))
        .or_else(|| screens.first().copied())
}

fn screens(frame: &eframe::Frame) -> Vec<Rect> {
    frame
        .winit_window()
        .into_iter()
        .flat_map(|w| w.available_monitors())
        .map(|m| {
            let r = Rect::from_min_size(
                pos2(m.position().x as f32, m.position().y as f32),
                vec2(m.size().width as f32, m.size().height as f32),
            );
            platform::work_area(r)
        })
        .collect()
}

struct SharedState {
    engine: AppEngine,
    window_view: TimerViewState,
    panel_view: TimerViewState,
    settings_view: SettingsState,
    panel_open: bool,
    panel_was_focused: bool,
    panel_closed_at: Option<Instant>,
    panel_anchor: Option<Rect>,
    settings_open: bool,
    focus_settings: bool,
    window_visible: bool,
    quitting: bool,
    pending_actions: Vec<AppAction>,
}

enum AppAction {
    View(ViewAction),
    Settings(SettingsAction),
}

struct MeantimeApp {
    shared: Arc<Mutex<SharedState>>,
    stub_mode: bool,
    _guard: Option<RunningGuard>,
    tray: Option<TrayIcon>,
    #[cfg(windows)]
    tray_light: bool,
    #[cfg(windows)]
    system_font: Option<system_font::SystemFont>,
    last_tray_signature: (bool, bool, String, Vec<String>),
    events: mpsc::Receiver<AppEvent>,
    net_tx: mpsc::Sender<NetRequest>,
    last_tick: Instant,
    clock: SystemClock,
    pending_background_hide: bool,
    root_frames: u8,
}

impl MeantimeApp {
    fn sync_tray(&mut self) {
        let Some(tray) = &self.tray else { return };
        let (running, pushing, tooltip, info_lines) = {
            let st = self.shared.lock().unwrap();
            (
                st.engine.live().is_running(),
                st.engine.pushing,
                st.engine.tray_tooltip(&self.clock),
                st.engine.status_info_lines(&self.clock),
            )
        };
        #[cfg(windows)]
        let light = platform::taskbar_light();
        #[cfg(not(windows))]
        let light = false;

        let icon_changed = {
            #[cfg(windows)]
            {
                let changed = light != self.tray_light || running != self.last_tray_signature.0;
                self.tray_light = light;
                changed
            }
            #[cfg(not(windows))]
            {
                running != self.last_tray_signature.0
            }
        };
        if icon_changed && let Ok(ico) = build_tray_icon(light, running) {
            let _ = tray.set_icon(Some(ico));
        }
        if tooltip != self.last_tray_signature.2 {
            let _ = tray.set_tooltip(Some(&tooltip));
        }
        if (running != self.last_tray_signature.0
            || pushing != self.last_tray_signature.1
            || info_lines != self.last_tray_signature.3)
            && let Ok(menu) = build_tray_menu(running, pushing, &info_lines)
        {
            tray.set_menu(Some(Box::new(menu)));
        }
        self.last_tray_signature = (running, pushing, tooltip, info_lines);
    }

    fn show_main_window(&self, ctx: &egui::Context, steal_focus: bool) {
        {
            let mut st = self.shared.lock().unwrap();
            st.panel_open = false;
            st.window_visible = true;
        }
        ctx.send_viewport_cmd_to(Id::ROOT, Cmd::Visible(true));
        ctx.send_viewport_cmd_to(Id::ROOT, Cmd::Minimized(false));
        if steal_focus {
            #[cfg(windows)]
            if !platform::activate_window(WINDOW_TITLE) {
                ctx.send_viewport_cmd_to(Id::ROOT, Cmd::Focus);
            }
            #[cfg(not(windows))]
            ctx.send_viewport_cmd_to(Id::ROOT, Cmd::Focus);
        } else {
            #[cfg(windows)]
            {
                platform::show_window_no_activate(WINDOW_TITLE);
            }
        }
        ctx.request_repaint_of(Id::ROOT);
        self.maybe_auto_pull();
    }

    fn maybe_auto_pull(&self) {
        if self.stub_mode {
            return;
        }
        let now = SystemTime::now();
        let should = {
            let mut st = self.shared.lock().unwrap();
            if st.engine.should_auto_pull(now) {
                st.engine.mark_auto_pull_attempted(now);
                true
            } else {
                false
            }
        };
        if should {
            self.start_pull();
        }
    }

    fn start_pull(&self) {
        let req = {
            let mut st = self.shared.lock().unwrap();
            if st.engine.pulling || !st.engine.logged_in() {
                return;
            }
            let (Some(base_url), Some(token)) = (
                st.engine.secrets.server().map(str::to_owned),
                st.engine.secrets.token().map(str::to_owned),
            ) else {
                return;
            };
            st.engine.pulling = true;
            st.engine.pull_error = None;
            NetRequest::Pull { base_url, token }
        };
        let _ = self.net_tx.send(req);
    }

    fn start_push(&self, confirmed_uncertain: bool) {
        let sub = {
            let mut st = self.shared.lock().unwrap();
            match st.engine.begin_push(SystemTime::now(), confirmed_uncertain) {
                Ok(sub) => sub,
                Err(_) => return,
            }
        };
        let _ = self.net_tx.send(NetRequest::Push(Box::new(sub)));
    }

    fn process_pending_actions(&mut self, ctx: &egui::Context) {
        let actions = {
            let mut st = self.shared.lock().unwrap();
            std::mem::take(&mut st.pending_actions)
        };
        for action in actions {
            match action {
                AppAction::View(v) => match v {
                    ViewAction::Pull => self.start_pull(),
                    ViewAction::OpenWindow => self.show_main_window(ctx, true),
                    ViewAction::OpenSettings => {
                        let mut st = self.shared.lock().unwrap();
                        st.panel_open = false;
                        st.settings_open = true;
                        st.focus_settings = true;
                        let snap = st.engine.secrets.server().map(str::to_owned);
                        if let Some(s) = snap {
                            st.settings_view.server_input = s;
                        }
                        st.settings_view.launch_at_login = platform::launch_enabled();
                    }
                    ViewAction::ClosePanel => {
                        let mut st = self.shared.lock().unwrap();
                        st.panel_open = false;
                    }
                    ViewAction::Push {
                        confirmed_uncertain,
                    } => self.start_push(confirmed_uncertain),
                },
                AppAction::Settings(s) => match s {
                    SettingsAction::Connect { server, token } => {
                        let _ = self.net_tx.send(NetRequest::Connect { server, token });
                    }
                    SettingsAction::Disconnect => {
                        let mut st = self.shared.lock().unwrap();
                        match st.engine.log_out() {
                            Ok(()) => st
                                .settings_view
                                .set_banner("Disconnected. Your timers are kept.".into(), false),
                            Err(e) => st.settings_view.set_banner(e, true),
                        }
                    }
                    SettingsAction::ChangeHotKey { action, combo } => {
                        let mut st = self.shared.lock().unwrap();
                        if let Err(msg) = st.engine.validate_shortcut_conflict(action, &combo) {
                            st.engine.hot_key_error = Some(msg);
                        } else if let Err(msg) = platform::register_hotkey(action, &combo) {
                            st.engine.hot_key_error = Some(msg);
                        } else {
                            st.engine.set_shortcut(action, combo);
                        }
                    }
                    SettingsAction::ClearHotKey(action) => {
                        platform::unregister_hotkey(action);
                        let mut st = self.shared.lock().unwrap();
                        st.engine.clear_shortcut(action);
                    }
                    SettingsAction::ColorModeChanged(mode) => {
                        ctx.set_theme(theme_preference(mode));
                        Palette::install(ctx);
                        ctx.request_repaint_of(Id::ROOT);
                        ctx.request_repaint_of(panel_id());
                        ctx.request_repaint_of(settings_id());
                    }
                    SettingsAction::Close => {
                        let mut st = self.shared.lock().unwrap();
                        st.settings_open = false;
                        st.settings_view.recording = None;
                    }
                },
            }
        }
    }

    fn process_events(&mut self, ctx: &egui::Context) {
        let mut pull_after_connect = false;
        for ev in self.events.try_iter() {
            match ev {
                AppEvent::TrayTogglePanel(anchor) => {
                    let opened = {
                        let mut st = self.shared.lock().unwrap();
                        if st.panel_open {
                            st.panel_open = false;
                            st.panel_closed_at = Some(Instant::now());
                            false
                        } else if st
                            .panel_closed_at
                            .is_some_and(|t| t.elapsed() < Duration::from_millis(250))
                        {
                            // Focus loss on mouse-down just closed the panel; don't reopen on mouse-up.
                            st.panel_closed_at = None;
                            false
                        } else {
                            st.panel_open = true;
                            st.panel_was_focused = false;
                            st.panel_closed_at = None;
                            st.panel_anchor = anchor;
                            true
                        }
                    };
                    if opened {
                        self.maybe_auto_pull();
                    }
                    ctx.request_repaint_of(panel_id());
                }
                AppEvent::TrayToggleTimer => {
                    let mut st = self.shared.lock().unwrap();
                    st.engine.toggle(SystemTime::now(), &self.clock);
                }
                AppEvent::OpenWindow => {
                    self.show_main_window(ctx, true);
                }
                AppEvent::Quit => {
                    let can_quit = {
                        let mut st = self.shared.lock().unwrap();
                        if st.engine.prepare_to_quit() {
                            st.quitting = true;
                            st.panel_open = false;
                            st.settings_open = false;
                            true
                        } else {
                            false
                        }
                    };
                    if can_quit {
                        for action in ShortcutAction::ALL {
                            platform::unregister_hotkey(action);
                        }
                        ctx.send_viewport_cmd_to(Id::ROOT, Cmd::Close);
                    } else {
                        self.show_main_window(ctx, true);
                    }
                }
                AppEvent::HotKey(action) => {
                    let recording = self.shared.lock().unwrap().settings_view.recording;
                    if let Some(target) = recording {
                        // A hotkey already owned by Meantime was pressed while recording; hand it to recorder.
                        let existing = self
                            .shared
                            .lock()
                            .unwrap()
                            .engine
                            .shortcuts
                            .get(&action)
                            .cloned();
                        if let Some(combo) = existing {
                            let mut st = self.shared.lock().unwrap();
                            st.settings_view.recording = None;
                            st.pending_actions.push(AppAction::Settings(
                                SettingsAction::ChangeHotKey {
                                    action: target,
                                    combo,
                                },
                            ));
                        }
                    } else {
                        match action {
                            ShortcutAction::Toggle => {
                                let mut st = self.shared.lock().unwrap();
                                st.engine.toggle(SystemTime::now(), &self.clock);
                            }
                            ShortcutAction::Panel => {
                                let opened = {
                                    let mut st = self.shared.lock().unwrap();
                                    st.panel_open = !st.panel_open;
                                    st.panel_was_focused = false;
                                    st.panel_closed_at = None;
                                    st.panel_open
                                };
                                if opened {
                                    self.maybe_auto_pull();
                                }
                            }
                        }
                    }
                }
                AppEvent::ThemeChanged => {
                    ctx.request_repaint_of(Id::ROOT);
                    ctx.request_repaint_of(panel_id());
                    ctx.request_repaint_of(settings_id());
                }
                AppEvent::Preview(cmd) => match cmd {
                    PreviewCommand::Mode(mode) => {
                        {
                            let mut st = self.shared.lock().unwrap();
                            st.engine.color_mode = mode;
                        }
                        ctx.set_theme(theme_preference(mode));
                        Palette::install(ctx);
                    }
                    PreviewCommand::View(view) => {
                        let mut st = self.shared.lock().unwrap();
                        st.panel_open = view == PreviewView::Panel;
                        st.settings_open = view == PreviewView::Settings;
                        st.window_view.editing_notes = view == PreviewView::Notes;
                        if view == PreviewView::Idle {
                            st.engine.idle_prompt = Some(IdlePrompt {
                                elapsed_before_idle: 3954.0,
                                idle_minutes: 7,
                            });
                        } else {
                            st.engine.idle_prompt = None;
                        }
                    }
                    PreviewCommand::Done => {
                        let mut st = self.shared.lock().unwrap();
                        st.quitting = true;
                        ctx.send_viewport_cmd_to(Id::ROOT, Cmd::Close);
                    }
                },
                AppEvent::ConnectDone(res) => {
                    let mut st = self.shared.lock().unwrap();
                    st.settings_view.busy = false;
                    match res {
                        Ok((origin, token, business)) => {
                            if let Err(err) =
                                st.engine
                                    .apply_connect_ok(origin.clone(), token, business.clone())
                            {
                                st.settings_view.set_banner(err, true);
                            } else {
                                st.settings_view.token_input.clear();
                                st.settings_view.server_input = origin;
                                let msg = if business.is_empty() {
                                    "Connected.".to_owned()
                                } else {
                                    format!("Connected to {business}.")
                                };
                                st.settings_view.set_banner(msg, false);
                                pull_after_connect = true;
                            }
                        }
                        Err(err) => {
                            st.settings_view.set_banner(err.to_string(), true);
                        }
                    }
                }
                AppEvent::PullDone(req_token, res) => {
                    let mut st = self.shared.lock().unwrap();
                    match res {
                        Ok(catalog) => {
                            if let Err(err) = st.engine.apply_pull_ok(catalog) {
                                st.engine.pull_error = Some(err.clone());
                                if st.settings_open {
                                    st.settings_view.set_banner(
                                        format!("Connected, but Pull failed: {err}"),
                                        true,
                                    );
                                }
                            } else if st.settings_open {
                                let label = st.engine.account_label().to_owned();
                                let msg = if label.is_empty() {
                                    "Connected.".to_owned()
                                } else {
                                    format!("Connected to {label}.")
                                };
                                st.settings_view.set_banner(msg, false);
                            }
                        }
                        Err(err) => {
                            let text = err.to_string();
                            st.engine.apply_pull_err(&req_token, err);
                            if st.settings_open {
                                st.settings_view.set_banner(
                                    format!("Connected, but Pull failed: {text}"),
                                    true,
                                );
                            }
                        }
                    }
                }
                AppEvent::PushDone(sub, res) => {
                    let mut st = self.shared.lock().unwrap();
                    match res {
                        Ok((id, secs)) => {
                            st.engine
                                .finish_push_ok(*sub, id, secs, SystemTime::now(), &self.clock)
                        }
                        Err(err) => st.engine.finish_push_err(*sub, err),
                    }
                }
            }
        }
        if pull_after_connect {
            self.start_pull();
        }
    }
}

impl eframe::App for MeantimeApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.process_events(ctx);
        self.process_pending_actions(ctx);

        // eframe 0.38 calls window.set_visible(true) at the end of frame 0 (post_rendering),
        // ignoring ViewportBuilder::with_visible(false). Request a second frame immediately and
        // hide the root window once post_rendering has run so --background launches stay in tray.
        if self.pending_background_hide {
            if self.root_frames == 0 {
                ctx.request_repaint_of(Id::ROOT);
            } else {
                self.pending_background_hide = false;
                if !self.shared.lock().unwrap().window_visible {
                    ctx.send_viewport_cmd_to(Id::ROOT, Cmd::Visible(false));
                    #[cfg(windows)]
                    {
                        platform::hide_window(WINDOW_TITLE);
                    }
                }
            }
        }
        self.root_frames = self.root_frames.saturating_add(1);

        // 1-second timer tick and idle monitor.
        if self.last_tick.elapsed() >= Duration::from_secs(1) {
            self.last_tick = Instant::now();
            let now = SystemTime::now();
            let idle_secs = if self.stub_mode {
                0.0
            } else {
                platform::seconds_since_last_input()
            };
            let surface_idle = {
                let mut st = self.shared.lock().unwrap();
                st.engine.on_tick(now, idle_secs, &self.clock)
            };
            if surface_idle {
                self.show_main_window(ctx, false);
            }
            ctx.request_repaint_of(Id::ROOT);
            if self.shared.lock().unwrap().panel_open {
                ctx.request_repaint_of(panel_id());
            }
        }
        ctx.request_repaint_after(Duration::from_millis(500));

        // Closing the Full Window hides it to the notification area instead of quitting.
        let quitting = self.shared.lock().unwrap().quitting;
        if !quitting && ctx.input(|i| i.viewport().close_requested()) {
            ctx.send_viewport_cmd(Cmd::CancelClose);
            ctx.send_viewport_cmd(Cmd::Visible(false));
            self.shared.lock().unwrap().window_visible = false;
        }

        // Ctrl+Q / Cmd+Q quits cleanly (unless a push is in flight).
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::Q)) {
            let can_quit = {
                let mut st = self.shared.lock().unwrap();
                if st.engine.prepare_to_quit() {
                    st.quitting = true;
                    true
                } else {
                    false
                }
            };
            if can_quit {
                for action in ShortcutAction::ALL {
                    platform::unregister_hotkey(action);
                }
                ctx.send_viewport_cmd_to(Id::ROOT, Cmd::Close);
            }
        }

        #[cfg(windows)]
        {
            let mode = self.shared.lock().unwrap().engine.color_mode;
            platform::sync_title_bar(ctx, WINDOW_TITLE, mode);
        }

        self.sync_tray();
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        #[cfg(windows)]
        if let Some(font) = &mut self.system_font {
            font.install_once(&ctx);
        }

        let palette = Palette::of(ui.visuals().dark_mode);
        let now = SystemTime::now();
        let stub = self.stub_mode;

        // Draw Full Window (ROOT viewport)
        {
            let mut st = self.shared.lock().unwrap();
            let SharedState {
                engine,
                window_view,
                pending_actions,
                ..
            } = &mut *st;
            let acts = window_view.draw(
                ui,
                engine,
                Presentation::Window,
                palette,
                &self.clock,
                now,
                stub,
            );
            pending_actions.extend(acts.into_iter().map(AppAction::View));
        }

        let areas = screens(frame);
        let scale = ctx.pixels_per_point();

        // Draw Timer Panel deferred viewport when open
        let (panel_open, panel_anchor) = {
            let st = self.shared.lock().unwrap();
            (st.panel_open, st.panel_anchor)
        };
        if panel_open {
            let mut builder = egui::ViewportBuilder::default()
                .with_title(PANEL_TITLE)
                .with_inner_size(PANEL_SIZE)
                .with_decorations(false)
                .with_resizable(false)
                .with_taskbar(false)
                .with_window_level(egui::WindowLevel::AlwaysOnTop)
                .with_icon(eframe::icon_data::from_png_bytes(APP_ICON).expect("bundled icon"));

            if let Some(icon_px) = panel_anchor
                && let Some(area_px) = monitor_at(&areas, icon_px.center())
            {
                let icon_pt = Rect::from_min_max(icon_px.min / scale, icon_px.max / scale);
                let area_pt = Rect::from_min_max(area_px.min / scale, area_px.max / scale);
                builder = builder.with_position(popup_origin(icon_pt, PANEL_SIZE, area_pt));
            } else if let Some(area_px) = areas.first().copied() {
                let area_pt = Rect::from_min_max(area_px.min / scale, area_px.max / scale);
                builder = builder.with_position(pos2(
                    (area_pt.right() - PANEL_SIZE.x - 16.0).max(area_pt.left() + 8.0),
                    (area_pt.bottom() - PANEL_SIZE.y - 16.0).max(area_pt.top() + 8.0),
                ));
            }

            let shared = self.shared.clone();
            let clock = self.clock;
            ctx.show_viewport_deferred(panel_id(), builder, move |ui, _| {
                let p = Palette::of(ui.visuals().dark_mode);
                let focused = ui.input(|i| i.viewport().focused);
                let close_req = ui.input(|i| i.viewport().close_requested());
                let mut st = shared.lock().unwrap();
                if close_req {
                    st.panel_open = false;
                    return;
                }
                match focused {
                    Some(true) => st.panel_was_focused = true,
                    Some(false) if st.panel_was_focused => {
                        st.panel_open = false;
                        st.panel_was_focused = false;
                        st.panel_closed_at = Some(Instant::now());
                        wake_root(ui.ctx());
                        return;
                    }
                    _ => {}
                }
                let SharedState {
                    engine,
                    panel_view,
                    pending_actions,
                    ..
                } = &mut *st;
                let acts = panel_view.draw(
                    ui,
                    engine,
                    Presentation::Panel,
                    p,
                    &clock,
                    SystemTime::now(),
                    stub,
                );
                let had_acts = !acts.is_empty();
                pending_actions.extend(acts.into_iter().map(AppAction::View));
                if had_acts {
                    wake_root(ui.ctx());
                }
            });
        }

        // Draw Settings deferred viewport when open
        let (settings_open, focus_settings) = {
            let mut st = self.shared.lock().unwrap();
            let focus = std::mem::take(&mut st.focus_settings);
            (st.settings_open, focus)
        };
        if settings_open {
            let settings_size = if let Some(area_px) = areas.first().copied() {
                let area_h = (area_px.height() / scale) - 64.0;
                vec2(
                    SETTINGS_SIZE.x,
                    area_h.clamp(SETTINGS_MIN.y, SETTINGS_SIZE.y),
                )
            } else {
                SETTINGS_SIZE
            };
            let builder = egui::ViewportBuilder::default()
                .with_title(SETTINGS_TITLE)
                .with_inner_size(settings_size)
                .with_min_inner_size(SETTINGS_MIN)
                .with_icon(eframe::icon_data::from_png_bytes(APP_ICON).expect("bundled icon"));
            let shared = self.shared.clone();
            ctx.show_viewport_deferred(settings_id(), builder, move |ui, _| {
                #[cfg(windows)]
                {
                    let mode = shared.lock().unwrap().engine.color_mode;
                    platform::sync_title_bar(ui.ctx(), SETTINGS_TITLE, mode);
                }
                if ui.input(|i| i.viewport().close_requested()) {
                    let mut st = shared.lock().unwrap();
                    st.settings_open = false;
                    st.settings_view.recording = None;
                    wake_root(ui.ctx());
                    return;
                }
                let p = Palette::of(ui.visuals().dark_mode);
                let mut st = shared.lock().unwrap();
                let SharedState {
                    engine,
                    settings_view,
                    pending_actions,
                    ..
                } = &mut *st;
                let acts = settings_view.draw(ui, engine, p);
                let had_acts = !acts.is_empty();
                pending_actions.extend(acts.into_iter().map(AppAction::Settings));
                if had_acts {
                    wake_root(ui.ctx());
                }
            });
            if focus_settings {
                ctx.send_viewport_cmd_to(settings_id(), Cmd::Minimized(false));
                ctx.send_viewport_cmd_to(settings_id(), Cmd::Focus);
            }
        }
    }
}

fn main() -> eframe::Result {
    let start_background = std::env::args().any(|a| a == "--background");
    let stub_choice = std::env::var_os("MEANTIME_STUB");
    let live_override = std::env::var_os("MEANTIME_LIVE").is_some_and(|v| v == "1" || v == "true");
    let stub_scenario =
        preview::stub_scenario(cfg!(windows), stub_choice.as_deref(), live_override);
    let stub_mode = stub_scenario.is_some();
    let clock = SystemClock;
    let now = SystemTime::now();

    let (engine, guard, live_data_dir) = if let Some(scenario) = stub_scenario {
        (scenario.build_engine(now, &clock), None, None)
    } else {
        let Some(dir) = data_dir() else {
            return Err(eframe::Error::AppCreation(Box::new(std::io::Error::other(
                "Could not determine Meantime data directory (%APPDATA%).",
            ))));
        };
        let guard = match RunningGuard::acquire(&dir) {
            Ok(Some(g)) => g,
            Ok(None) => {
                // Another Meantime instance is already running; wake its window and exit.
                platform::signal_existing_instance(&dir);
                return Ok(());
            }
            Err(e) => return Err(eframe::Error::AppCreation(Box::new(e))),
        };
        (
            AppEngine::load(dir.clone(), now, &clock),
            Some(guard),
            Some(dir),
        )
    };

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(WINDOW_TITLE)
            .with_inner_size(WINDOW_SIZE)
            .with_min_inner_size(WINDOW_MIN)
            .with_visible(!start_background)
            .with_icon(eframe::icon_data::from_png_bytes(APP_ICON).expect("bundled icon")),
        #[cfg(windows)]
        wgpu_options: {
            let mut setup = eframe::egui_wgpu::WgpuSetupCreateNew::without_display_handle();
            setup.power_preference = wgpu::PowerPreference::LowPower;
            setup.instance_descriptor.backends = wgpu::Backends::DX12;
            setup
                .instance_descriptor
                .backend_options
                .dx12
                .presentation_system = wgpu::Dx12SwapchainKind::DxgiFromVisual;
            eframe::WgpuConfiguration {
                wgpu_setup: setup.into(),
                ..Default::default()
            }
        },
        ..Default::default()
    };

    eframe::run_native(
        "Meantime",
        options,
        Box::new(move |cc| {
            #[cfg(windows)]
            cc.egui_ctx
                .add_plugin(theme::WindowsAppTheme::new(platform::app_theme));

            cc.egui_ctx.set_theme(theme_preference(engine.color_mode));
            Palette::install(&cc.egui_ctx);

            let (tx, events) = mpsc::channel::<AppEvent>();
            let (net_tx, net_rx) = mpsc::channel::<NetRequest>();
            spawn_net_worker(stub_mode, net_rx, tx.clone(), cc.egui_ctx.clone());

            let running = engine.live().is_running();
            let pushing = engine.pushing;
            let info_lines = engine.status_info_lines(&clock);
            let tooltip = engine.tray_tooltip(&clock);
            let menu = build_tray_menu(running, pushing, &info_lines)?;
            #[cfg(windows)]
            let tray_light = platform::taskbar_light();

            let builder = TrayIconBuilder::new()
                .with_menu(Box::new(menu))
                .with_menu_on_left_click(false)
                .with_menu_on_right_click(true)
                .with_tooltip(&tooltip);
            #[cfg(windows)]
            let tray = builder
                .with_icon(build_tray_icon(tray_light, running)?)
                .build()?;
            #[cfg(not(windows))]
            let tray = builder
                .with_icon_templated(build_tray_icon(false, running)?)
                .build()?;

            #[cfg(windows)]
            {
                let tx_win = tx.clone();
                let ctx_win = cc.egui_ctx.clone();
                platform::watch_tray_window(tray.window_handle().cast(), move |msg| {
                    match msg {
                        platform::TrayMessage::ThemeChanged => {
                            let _ = tx_win.send(AppEvent::ThemeChanged);
                        }
                        platform::TrayMessage::HotKey(action) => {
                            let _ = tx_win.send(AppEvent::HotKey(action));
                        }
                    }
                    wake_root(&ctx_win);
                });
            }

            let tx_tray = tx.clone();
            let ctx_tray = cc.egui_ctx.clone();
            TrayIconEvent::set_event_handler(Some(move |event| {
                if let TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    rect,
                    position,
                    ..
                } = event
                {
                    let origin = if rect.size.width == 0 || rect.size.height == 0 {
                        position
                    } else {
                        rect.position
                    };
                    let icon = Rect::from_min_size(
                        pos2(origin.x as f32, origin.y as f32),
                        vec2(rect.size.width as f32, rect.size.height as f32),
                    );
                    let _ = tx_tray.send(AppEvent::TrayTogglePanel(Some(icon)));
                    wake_root(&ctx_tray);
                }
            }));

            let tx_menu = tx.clone();
            let ctx_menu = cc.egui_ctx.clone();
            MenuEvent::set_event_handler(Some(Arc::new(move |event| {
                match event.id.as_ref() {
                    "toggle" => {
                        let _ = tx_menu.send(AppEvent::TrayToggleTimer);
                    }
                    "open" => {
                        let _ = tx_menu.send(AppEvent::OpenWindow);
                    }
                    "quit" => {
                        let _ = tx_menu.send(AppEvent::Quit);
                    }
                    _ => return,
                }
                wake_root(&ctx_menu);
            })));

            // Register saved global shortcuts at launch (none by default).
            let mut engine = engine;
            let saved_shortcuts: Vec<_> = engine
                .shortcuts
                .iter()
                .map(|(&a, c)| (a, c.clone()))
                .collect();
            for (action, combo) in saved_shortcuts {
                if let Err(err) = platform::register_hotkey(action, &combo) {
                    engine.hot_key_error = Some(format!("{}: {err}", action.title()));
                }
            }

            if let Some(dir) = live_data_dir {
                let tx_show = tx.clone();
                let ctx_show = cc.egui_ctx.clone();
                platform::watch_show_signal(&dir, move || {
                    let _ = tx_show.send(AppEvent::OpenWindow);
                    wake_root(&ctx_show);
                });
            }

            let settings_view = SettingsState::new(&engine);
            let initial_preview = PreviewView::requested();
            if initial_preview.is_some() {
                let tx_prev = tx.clone();
                let ctx_prev = cc.egui_ctx.clone();
                preview::spawn_stdin_controller(move |cmd| {
                    let _ = tx_prev.send(AppEvent::Preview(cmd));
                    wake_root(&ctx_prev);
                });
            }

            let mut window_view = TimerViewState::default();
            if initial_preview == Some(PreviewView::Notes) {
                window_view.editing_notes = true;
            }
            if initial_preview == Some(PreviewView::Idle) {
                engine.idle_prompt = Some(IdlePrompt {
                    elapsed_before_idle: 3954.0,
                    idle_minutes: 7,
                });
            }

            let shared = Arc::new(Mutex::new(SharedState {
                engine,
                window_view,
                panel_view: TimerViewState::default(),
                settings_view,
                panel_open: initial_preview == Some(PreviewView::Panel),
                panel_was_focused: false,
                panel_closed_at: None,
                panel_anchor: None,
                settings_open: initial_preview == Some(PreviewView::Settings),
                focus_settings: false,
                window_visible: !start_background,
                quitting: false,
                pending_actions: Vec::new(),
            }));

            let app = MeantimeApp {
                shared,
                stub_mode,
                _guard: guard,
                tray: Some(tray),
                #[cfg(windows)]
                tray_light,
                #[cfg(windows)]
                system_font: system_font::SystemFont::from_system(),
                last_tray_signature: (running, pushing, tooltip, info_lines),
                events,
                net_tx,
                last_tick: Instant::now(),
                clock,
                pending_background_hide: start_background,
                root_frames: 0,
            };
            app.maybe_auto_pull();
            Ok(Box::new(app))
        }),
    )
}

#[cfg(test)]
mod tray_tests {
    use super::tray_menu_lines;

    #[test]
    fn tray_menu_escapes_ampersands_and_splits_multiline_notes() {
        let lines = vec![
            "Smith & Jones › Website".to_owned(),
            "Design · First line\nSecond & final line\n\n".to_owned(),
        ];
        assert_eq!(
            tray_menu_lines(&lines),
            vec![
                "Smith && Jones › Website",
                "Design · First line",
                "Second && final line",
            ]
        );
    }
}
