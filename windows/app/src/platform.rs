//! OS-specific integrations: Windows theme & DWM title bars, idle detection (`GetLastInputInfo`),
//! global hotkeys (`RegisterHotKey`), Launch at login (`HKCU\...\Run`), window activation,
//! and monitor work-area lookup. Non-Windows builds supply safe dev fallbacks.

#[cfg(not(windows))]
use eframe::egui;
use eframe::egui::{Key, Modifiers};
use meantime_core::KeyCombo;
#[cfg(not(windows))]
use meantime_core::ShortcutAction;

/// Convert an egui key press into a Windows `KeyCombo` for the shortcut recorder.
/// Requires Ctrl, Alt, or Win/Cmd so plain typing cannot become a global shortcut.
pub fn combo_from_egui_key(key: Key, mods: Modifiers) -> Option<KeyCombo> {
    #[cfg(windows)]
    let win_down = mods.mac_cmd || win_key_down();
    #[cfg(not(windows))]
    let win_down = mods.mac_cmd;
    combo_from_key_and_flags(key, mods.ctrl, mods.alt, mods.shift, win_down)
}

pub fn combo_from_key_and_flags(
    key: Key,
    ctrl: bool,
    alt: bool,
    shift: bool,
    win: bool,
) -> Option<KeyCombo> {
    let mut win_mods = 0u32;
    if ctrl {
        win_mods |= KeyCombo::MOD_CONTROL;
    }
    if alt {
        win_mods |= KeyCombo::MOD_ALT;
    }
    if shift {
        win_mods |= KeyCombo::MOD_SHIFT;
    }
    if win {
        win_mods |= KeyCombo::MOD_WIN;
    }
    if !KeyCombo::has_required_modifier(win_mods) {
        return None;
    }
    let (vk, name) = egui_key_to_vk(key)?;
    Some(KeyCombo {
        vk,
        modifiers: win_mods,
        label: KeyCombo::format_label(win_mods, name),
    })
}

fn egui_key_to_vk(key: Key) -> Option<(u32, &'static str)> {
    Some(match key {
        Key::A => (0x41, "A"),
        Key::B => (0x42, "B"),
        Key::C => (0x43, "C"),
        Key::D => (0x44, "D"),
        Key::E => (0x45, "E"),
        Key::F => (0x46, "F"),
        Key::G => (0x47, "G"),
        Key::H => (0x48, "H"),
        Key::I => (0x49, "I"),
        Key::J => (0x4A, "J"),
        Key::K => (0x4B, "K"),
        Key::L => (0x4C, "L"),
        Key::M => (0x4D, "M"),
        Key::N => (0x4E, "N"),
        Key::O => (0x4F, "O"),
        Key::P => (0x50, "P"),
        Key::Q => (0x51, "Q"),
        Key::R => (0x52, "R"),
        Key::S => (0x53, "S"),
        Key::T => (0x54, "T"),
        Key::U => (0x55, "U"),
        Key::V => (0x56, "V"),
        Key::W => (0x57, "W"),
        Key::X => (0x58, "X"),
        Key::Y => (0x59, "Y"),
        Key::Z => (0x5A, "Z"),
        Key::Num0 => (0x30, "0"),
        Key::Num1 => (0x31, "1"),
        Key::Num2 => (0x32, "2"),
        Key::Num3 => (0x33, "3"),
        Key::Num4 => (0x34, "4"),
        Key::Num5 => (0x35, "5"),
        Key::Num6 => (0x36, "6"),
        Key::Num7 => (0x37, "7"),
        Key::Num8 => (0x38, "8"),
        Key::Num9 => (0x39, "9"),
        Key::F1 => (0x70, "F1"),
        Key::F2 => (0x71, "F2"),
        Key::F3 => (0x72, "F3"),
        Key::F4 => (0x73, "F4"),
        Key::F5 => (0x74, "F5"),
        Key::F6 => (0x75, "F6"),
        Key::F7 => (0x76, "F7"),
        Key::F8 => (0x77, "F8"),
        Key::F9 => (0x78, "F9"),
        Key::F10 => (0x79, "F10"),
        Key::F11 => (0x7A, "F11"),
        Key::F12 => (0x7B, "F12"),
        Key::Space => (0x20, "Space"),
        Key::ArrowUp => (0x26, "Up"),
        Key::ArrowDown => (0x28, "Down"),
        Key::ArrowLeft => (0x25, "Left"),
        Key::ArrowRight => (0x27, "Right"),
        Key::Home => (0x24, "Home"),
        Key::End => (0x23, "End"),
        Key::PageUp => (0x21, "PageUp"),
        Key::PageDown => (0x22, "PageDown"),
        Key::Insert => (0x2D, "Insert"),
        Key::Delete => (0x2E, "Delete"),
        Key::Minus => (0xBD, "-"),
        Key::Equals => (0xBB, "="),
        Key::OpenBracket => (0xDB, "["),
        Key::CloseBracket => (0xDD, "]"),
        Key::Semicolon => (0xBA, ";"),
        Key::Comma => (0xBC, ","),
        Key::Period => (0xBE, "."),
        Key::Slash => (0xBF, "/"),
        Key::Backslash => (0xDC, "\\"),
        Key::Backtick => (0xC0, "`"),
        _ => return None,
    })
}

#[cfg(not(windows))]
pub fn seconds_since_last_input() -> f64 {
    0.0
}

#[cfg(not(windows))]
pub fn launch_enabled() -> bool {
    false
}

#[cfg(not(windows))]
pub fn launch_at_login(_enable: bool) -> std::io::Result<()> {
    Ok(())
}

#[cfg(not(windows))]
pub fn register_hotkey(_action: ShortcutAction, _combo: &KeyCombo) -> Result<(), String> {
    Ok(())
}

#[cfg(not(windows))]
pub fn unregister_hotkey(_action: ShortcutAction) {}

#[cfg(not(windows))]
pub fn work_area(monitor: egui::Rect) -> egui::Rect {
    monitor
}

#[cfg(not(windows))]
pub fn signal_existing_instance(_data_dir: &std::path::Path) -> bool {
    false
}

#[cfg(not(windows))]
pub fn watch_show_signal(_data_dir: &std::path::Path, _on_show: impl Fn() + Send + 'static) {}

#[cfg(windows)]
pub use win::*;

#[cfg(windows)]
mod win {
    use crate::palette::Palette;
    use eframe::egui::{self, Color32, Context, Rect, SystemTheme, Theme, ViewportCommand, pos2};
    use meantime_core::{ColorMode, KeyCombo, ShortcutAction};
    use std::cell::Cell;
    use std::ffi::c_void;
    use std::io;
    use std::os::windows::{ffi::OsStrExt, process::CommandExt};
    use std::process::Command;
    use std::ptr;

    type Hwnd = *mut c_void;
    type Subclass = unsafe extern "system" fn(Hwnd, u32, usize, isize, usize, usize) -> isize;

    const HKCU: Hwnd = -2147483647isize as Hwnd;
    const PERSONALIZE: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";
    const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    const MOD_NOREPEAT: u32 = 0x4000;
    const WM_SETTINGCHANGE: u32 = 0x001a;
    const WM_SHOWWINDOW: u32 = 0x0018;
    const WM_DPICHANGED: u32 = 0x02e0;
    const WM_NCACTIVATE: u32 = 0x0086;
    const WM_NCDESTROY: u32 = 0x0082;
    const WM_HOTKEY: u32 = 0x0312;
    const DWMWA_CAPTION_COLOR: u32 = 35;
    const DWMWA_TEXT_COLOR: u32 = 36;
    const VK_LWIN: i32 = 0x5B;
    const VK_RWIN: i32 = 0x5C;
    const EVENT_MODIFY_STATE: u32 = 0x0002;
    const INFINITE: u32 = 0xFFFF_FFFF;
    const WAIT_OBJECT_0: u32 = 0;

    type TrayCallback = Box<dyn Fn(TrayMessage)>;

    thread_local! {
        static TRAY_HWND: Cell<Hwnd> = const { Cell::new(ptr::null_mut()) };
        static TRAY_CALLBACK: std::cell::RefCell<Option<TrayCallback>> = const { std::cell::RefCell::new(None) };
        static ACTIVE_HOTKEYS: std::cell::RefCell<[(i32, Option<KeyCombo>); 2]> =
            const { std::cell::RefCell::new([(0, None), (0, None)]) };
    }

    #[derive(Clone, Copy, Debug)]
    pub enum TrayMessage {
        ThemeChanged,
        HotKey(ShortcutAction),
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(Some(0)).collect()
    }

    #[repr(C)]
    struct LastInputInfo {
        cb_size: u32,
        dw_time: u32,
    }

    #[repr(C)]
    struct MonitorInfo {
        cb_size: u32,
        rc_monitor: [i32; 4],
        rc_work: [i32; 4],
        dw_flags: u32,
    }

    #[link(name = "comctl32")]
    unsafe extern "system" {
        fn SetWindowSubclass(hwnd: Hwnd, proc: Subclass, id: usize, data: usize) -> i32;
        fn GetWindowSubclass(hwnd: Hwnd, proc: Subclass, id: usize, data: *mut usize) -> i32;
        fn RemoveWindowSubclass(hwnd: Hwnd, proc: Subclass, id: usize) -> i32;
        fn DefSubclassProc(hwnd: Hwnd, msg: u32, w: usize, l: isize) -> isize;
    }

    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn RegGetValueW(
            key: Hwnd,
            sub: *const u16,
            value: *const u16,
            flags: u32,
            kind: *mut u32,
            data: *mut c_void,
            bytes: *mut u32,
        ) -> i32;
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn SystemParametersInfoW(action: u32, param: u32, data: *mut c_void, flags: u32) -> i32;
        fn EnumThreadWindows(
            thread: u32,
            callback: unsafe extern "system" fn(Hwnd, isize) -> i32,
            param: isize,
        ) -> i32;
        fn GetWindowTextW(hwnd: Hwnd, text: *mut u16, len: i32) -> i32;
        fn GetForegroundWindow() -> Hwnd;
        fn SetForegroundWindow(hwnd: Hwnd) -> i32;
        fn SetFocus(hwnd: Hwnd) -> Hwnd;
        fn ShowWindow(hwnd: Hwnd, command: i32) -> i32;
        fn IsIconic(hwnd: Hwnd) -> i32;
        fn GetLastInputInfo(plii: *mut LastInputInfo) -> i32;
        fn RegisterHotKey(hwnd: Hwnd, id: i32, fs_modifiers: u32, vk: u32) -> i32;
        fn UnregisterHotKey(hwnd: Hwnd, id: i32) -> i32;
        fn GetAsyncKeyState(vkey: i32) -> i16;
        fn MonitorFromPoint(pt: i64, flags: u32) -> *mut c_void;
        fn GetMonitorInfoW(hmonitor: *mut c_void, lpmi: *mut MonitorInfo) -> i32;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentThreadId() -> u32;
        fn GetTickCount() -> u32;
        fn CreateEventW(
            attrs: *mut c_void,
            manual_reset: i32,
            initial_state: i32,
            name: *const u16,
        ) -> Hwnd;
        fn OpenEventW(desired_access: u32, inherit_handle: i32, name: *const u16) -> Hwnd;
        fn SetEvent(handle: Hwnd) -> i32;
        fn WaitForSingleObject(handle: Hwnd, millis: u32) -> u32;
        fn CloseHandle(handle: Hwnd) -> i32;
    }

    pub(super) fn win_key_down() -> bool {
        unsafe { (GetAsyncKeyState(VK_LWIN) < 0) || (GetAsyncKeyState(VK_RWIN) < 0) }
    }

    fn show_event_name(data_dir: &std::path::Path) -> Vec<u16> {
        let mut hash: u64 = 0xcbf29ce484222325;
        for b in data_dir.to_string_lossy().to_lowercase().as_bytes() {
            hash ^= u64::from(*b);
            hash = hash.wrapping_mul(0x100000001b3);
        }
        wide(&format!(r"Local\MeantimeShowWindow_{hash:016x}"))
    }

    /// Wake an already-running Meantime instance for this data directory so it presents its window.
    pub fn signal_existing_instance(data_dir: &std::path::Path) -> bool {
        let name = show_event_name(data_dir);
        let handle = unsafe { OpenEventW(EVENT_MODIFY_STATE, 0, name.as_ptr()) };
        if handle.is_null() {
            return false;
        }
        let ok = unsafe { SetEvent(handle) } != 0;
        unsafe { CloseHandle(handle) };
        ok
    }

    /// Listen on a per-data-dir named Windows event so a second launch wakes the main window.
    pub fn watch_show_signal(data_dir: &std::path::Path, on_show: impl Fn() + Send + 'static) {
        let name = show_event_name(data_dir);
        let handle = unsafe { CreateEventW(ptr::null_mut(), 0, 0, name.as_ptr()) };
        if handle.is_null() {
            return;
        }
        let raw = handle as usize;
        std::thread::spawn(move || {
            let h = raw as Hwnd;
            loop {
                let res = unsafe { WaitForSingleObject(h, INFINITE) };
                if res == WAIT_OBJECT_0 {
                    on_show();
                } else {
                    break;
                }
            }
            unsafe { CloseHandle(h) };
        });
    }

    #[link(name = "dwmapi")]
    unsafe extern "system" {
        fn DwmSetWindowAttribute(
            hwnd: Hwnd,
            attribute: u32,
            value: *const c_void,
            size: u32,
        ) -> i32;
    }

    fn personalization_light(name: &str) -> Option<bool> {
        let mut value = 0u32;
        let mut bytes = 4;
        unsafe {
            RegGetValueW(
                HKCU,
                wide(PERSONALIZE).as_ptr(),
                wide(name).as_ptr(),
                0x10,
                ptr::null_mut(),
                (&raw mut value).cast(),
                &mut bytes,
            ) == 0
        }
        .then_some(value != 0)
    }

    pub fn taskbar_light() -> bool {
        personalization_light("SystemUsesLightTheme").unwrap_or(false)
    }

    pub fn app_theme() -> Option<Theme> {
        personalization_light("AppsUseLightTheme").map(|light| {
            if light || high_contrast() {
                Theme::Light
            } else {
                Theme::Dark
            }
        })
    }

    fn high_contrast() -> bool {
        #[repr(C)]
        struct HighContrast {
            size: u32,
            flags: u32,
            default_scheme: *mut u16,
        }
        let mut contrast = HighContrast {
            size: std::mem::size_of::<HighContrast>() as u32,
            flags: 0,
            default_scheme: ptr::null_mut(),
        };
        let ok =
            unsafe { SystemParametersInfoW(0x0042, contrast.size, (&raw mut contrast).cast(), 0) };
        ok != 0 && contrast.flags & 1 != 0
    }

    /// Subclass tray-icon's persistent message window for `WM_SETTINGCHANGE` and `WM_HOTKEY`.
    pub fn watch_tray_window(hwnd: Hwnd, on_message: impl Fn(TrayMessage) + 'static) {
        unsafe extern "system" fn tray_proc(
            hwnd: Hwnd,
            msg: u32,
            w: usize,
            l: isize,
            id: usize,
            _: usize,
        ) -> isize {
            match msg {
                WM_SETTINGCHANGE => {
                    TRAY_CALLBACK.with_borrow(|cb| {
                        if let Some(cb) = cb {
                            cb(TrayMessage::ThemeChanged);
                        }
                    });
                }
                WM_HOTKEY => {
                    let action = match w as i32 {
                        1 | 11 => Some(ShortcutAction::Panel),
                        2 | 12 => Some(ShortcutAction::Toggle),
                        _ => None,
                    };
                    if let Some(action) = action {
                        TRAY_CALLBACK.with_borrow(|cb| {
                            if let Some(cb) = cb {
                                cb(TrayMessage::HotKey(action));
                            }
                        });
                    }
                }
                WM_NCDESTROY => {
                    unsafe {
                        RemoveWindowSubclass(hwnd, tray_proc, id);
                    }
                    TRAY_HWND.set(ptr::null_mut());
                    TRAY_CALLBACK.with_borrow_mut(|cb| *cb = None);
                    ACTIVE_HOTKEYS.with_borrow_mut(|slots| *slots = [(0, None), (0, None)]);
                }
                _ => {}
            }
            unsafe { DefSubclassProc(hwnd, msg, w, l) }
        }
        TRAY_HWND.set(hwnd);
        TRAY_CALLBACK.with_borrow_mut(|cb| *cb = Some(Box::new(on_message)));
        unsafe {
            SetWindowSubclass(hwnd, tray_proc, 1, 0);
        }
    }

    fn action_slot(action: ShortcutAction) -> usize {
        match action {
            ShortcutAction::Panel => 0,
            ShortcutAction::Toggle => 1,
        }
    }

    pub fn register_hotkey(action: ShortcutAction, combo: &KeyCombo) -> Result<(), String> {
        let hwnd = TRAY_HWND.get();
        if hwnd.is_null() {
            return Err("Meantime's shortcut handler isn't available. Reopen Meantime.".into());
        }
        let slot = action_slot(action);
        let (old_id, old_combo) = ACTIVE_HOTKEYS.with_borrow(|slots| slots[slot].clone());
        if old_id != 0 && old_combo.as_ref() == Some(combo) {
            return Ok(());
        }
        let base = action.hotkey_id();
        let new_id = if old_id == base { base + 10 } else { base };
        let ok = unsafe { RegisterHotKey(hwnd, new_id, combo.modifiers | MOD_NOREPEAT, combo.vk) };
        if ok != 0 {
            if old_id != 0 {
                unsafe {
                    UnregisterHotKey(hwnd, old_id);
                }
            }
            ACTIVE_HOTKEYS.with_borrow_mut(|slots| slots[slot] = (new_id, Some(combo.clone())));
            Ok(())
        } else {
            let code = io::Error::last_os_error();
            let suffix = if old_id != 0 {
                " The previous shortcut has been kept."
            } else {
                " Choose another shortcut in Settings."
            };
            Err(format!(
                "Couldn't register {} ({code}). It may be in use by another app.{suffix}",
                combo.label
            ))
        }
    }

    pub fn unregister_hotkey(action: ShortcutAction) {
        let hwnd = TRAY_HWND.get();
        let slot = action_slot(action);
        let old_id = ACTIVE_HOTKEYS.with_borrow_mut(|slots| {
            let id = slots[slot].0;
            slots[slot] = (0, None);
            id
        });
        if !hwnd.is_null() {
            if old_id != 0 {
                unsafe {
                    UnregisterHotKey(hwnd, old_id);
                }
            } else {
                unsafe {
                    UnregisterHotKey(hwnd, action.hotkey_id());
                }
            }
        }
    }

    pub fn seconds_since_last_input() -> f64 {
        let mut lii = LastInputInfo {
            cb_size: std::mem::size_of::<LastInputInfo>() as u32,
            dw_time: 0,
        };
        if unsafe { GetLastInputInfo(&raw mut lii) } == 0 {
            return 0.0;
        }
        let now_ms = unsafe { GetTickCount() };
        f64::from(now_ms.wrapping_sub(lii.dw_time)) / 1000.0
    }

    pub fn work_area(monitor: Rect) -> Rect {
        let cx = monitor.center().x.round() as i32;
        let cy = monitor.center().y.round() as i32;
        let pt = ((i64::from(cy as u32)) << 32) | i64::from(cx as u32);
        let hmon = unsafe { MonitorFromPoint(pt, 2) }; // MONITOR_DEFAULTTONEAREST
        if hmon.is_null() {
            return monitor;
        }
        let mut info = MonitorInfo {
            cb_size: std::mem::size_of::<MonitorInfo>() as u32,
            rc_monitor: [0; 4],
            rc_work: [0; 4],
            dw_flags: 0,
        };
        if unsafe { GetMonitorInfoW(hmon, &raw mut info) } == 0 {
            return monitor;
        }
        Rect::from_min_max(
            pos2(info.rc_work[0] as f32, info.rc_work[1] as f32),
            pos2(info.rc_work[2] as f32, info.rc_work[3] as f32),
        )
    }

    fn window_named(title: &str) -> Option<Hwnd> {
        let mut search: (Vec<u16>, Hwnd) = (title.encode_utf16().collect(), ptr::null_mut());
        unsafe extern "system" fn visit(hwnd: Hwnd, data: isize) -> i32 {
            let (title, found) = unsafe { &mut *(data as *mut (Vec<u16>, Hwnd)) };
            let mut name = [0u16; 96];
            let n = unsafe { GetWindowTextW(hwnd, name.as_mut_ptr(), name.len() as i32) };
            if n < 0 || &name[..n as usize] != title.as_slice() {
                return 1;
            }
            *found = hwnd;
            0
        }
        unsafe { EnumThreadWindows(GetCurrentThreadId(), visit, (&raw mut search) as isize) };
        (!search.1.is_null()).then_some(search.1)
    }

    pub fn activate_window(title: &str) -> bool {
        let Some(hwnd) = window_named(title) else {
            return false;
        };
        unsafe {
            ShowWindow(hwnd, if IsIconic(hwnd) != 0 { 9 } else { 5 });
            SetForegroundWindow(hwnd);
            if GetForegroundWindow() == hwnd {
                SetFocus(hwnd);
                return true;
            }
        }
        false
    }

    pub fn show_window_no_activate(title: &str) -> bool {
        let Some(hwnd) = window_named(title) else {
            return false;
        };
        unsafe {
            ShowWindow(hwnd, 4); // SW_SHOWNOACTIVATE
        }
        true
    }

    pub fn hide_window(title: &str) -> bool {
        let Some(hwnd) = window_named(title) else {
            return false;
        };
        unsafe {
            ShowWindow(hwnd, 0); // SW_HIDE
        }
        true
    }

    #[derive(Clone, Copy, PartialEq, Eq)]
    struct TitleBarAppearance {
        theme: SystemTheme,
        caption: u32,
        active_text: u32,
        inactive_text: u32,
    }

    impl TitleBarAppearance {
        fn for_mode(mode: ColorMode) -> Self {
            match mode {
                ColorMode::System => Self {
                    theme: SystemTheme::SystemDefault,
                    caption: u32::MAX,
                    active_text: u32::MAX,
                    inactive_text: u32::MAX,
                },
                ColorMode::Light | ColorMode::Dark => {
                    let dark = mode == ColorMode::Dark;
                    let palette = Palette::of(dark);
                    let colorref = |c: Color32| u32::from_le_bytes([c.r(), c.g(), c.b(), 0]);
                    Self {
                        theme: if dark {
                            SystemTheme::Dark
                        } else {
                            SystemTheme::Light
                        },
                        caption: colorref(palette.surface),
                        active_text: colorref(palette.primary),
                        inactive_text: colorref(palette.inactive_caption_text()),
                    }
                }
            }
        }

        fn colors(self, active: bool) -> [u32; 2] {
            [
                self.caption,
                if active {
                    self.active_text
                } else {
                    self.inactive_text
                },
            ]
        }
    }

    #[derive(Clone)]
    struct TitleBar {
        ctx: Context,
        id: egui::ViewportId,
        appearance: TitleBarAppearance,
    }

    impl TitleBar {
        fn apply(&self, hwnd: Hwnd) {
            let active = hwnd == unsafe { GetForegroundWindow() };
            let [caption, text] = self.appearance.colors(active);
            set_dwm_color(hwnd, DWMWA_CAPTION_COLOR, caption);
            set_dwm_color(hwnd, DWMWA_TEXT_COLOR, text);
            self.ctx
                .send_viewport_cmd_to(self.id, ViewportCommand::SetTheme(self.appearance.theme));
        }
    }

    fn set_dwm_color(hwnd: Hwnd, attr: u32, color: u32) {
        unsafe { DwmSetWindowAttribute(hwnd, attr, (&raw const color).cast(), 4) };
    }

    unsafe extern "system" fn title_bar_proc(
        hwnd: Hwnd,
        msg: u32,
        w: usize,
        l: isize,
        id: usize,
        data: usize,
    ) -> isize {
        if msg == WM_NCDESTROY {
            unsafe {
                RemoveWindowSubclass(hwnd, title_bar_proc, id);
                drop(Box::from_raw(data as *mut TitleBar));
            }
            return unsafe { DefSubclassProc(hwnd, msg, w, l) };
        }
        if msg == WM_NCACTIVATE {
            let appearance = unsafe { (*(data as *const TitleBar)).appearance };
            let [_, text] = appearance.colors(w != 0);
            if text != u32::MAX {
                set_dwm_color(hwnd, DWMWA_TEXT_COLOR, text);
            }
        }
        let result = unsafe { DefSubclassProc(hwnd, msg, w, l) };
        if matches!(msg, WM_SETTINGCHANGE | WM_DPICHANGED) || (msg == WM_SHOWWINDOW && w != 0) {
            let mut current = 0;
            if unsafe { GetWindowSubclass(hwnd, title_bar_proc, id, &mut current) } != 0 {
                let state = unsafe { (*(current as *const TitleBar)).clone() };
                state.apply(hwnd);
            }
        }
        result
    }

    pub fn sync_title_bar(ctx: &Context, title: &str, mode: ColorMode) {
        let Some(hwnd) = window_named(title) else {
            return;
        };
        let appearance = TitleBarAppearance::for_mode(mode);
        let mut data = 0;
        if unsafe { GetWindowSubclass(hwnd, title_bar_proc, 1, &mut data) } != 0 {
            let state = unsafe { &mut *(data as *mut TitleBar) };
            if state.appearance != appearance {
                state.appearance = appearance;
                state.clone().apply(hwnd);
            }
        } else {
            let state = TitleBar {
                ctx: ctx.clone(),
                id: ctx.viewport_id(),
                appearance,
            };
            let owned = Box::into_raw(Box::new(state.clone()));
            if unsafe { SetWindowSubclass(hwnd, title_bar_proc, 1, owned as usize) } == 0 {
                unsafe { drop(Box::from_raw(owned)) };
            }
            state.apply(hwnd);
        }
    }

    pub fn launch_enabled() -> bool {
        let mut value = vec![0u16; 32768];
        let mut bytes = (value.len() * 2) as u32;
        let result = unsafe {
            RegGetValueW(
                HKCU,
                wide(RUN_KEY).as_ptr(),
                wide("Meantime").as_ptr(),
                2,
                ptr::null_mut(),
                value.as_mut_ptr().cast(),
                &mut bytes,
            )
        };
        let Ok(exe) = std::env::current_exe() else {
            return false;
        };
        let bare: Vec<u16> = Some(34)
            .into_iter()
            .chain(exe.as_os_str().encode_wide())
            .chain([34, 0])
            .collect();
        let with_bg: Vec<u16> = Some(34)
            .into_iter()
            .chain(exe.as_os_str().encode_wide())
            .chain("\"".encode_utf16())
            .chain(" --background".encode_utf16())
            .chain(Some(0))
            .collect();
        let actual = value.get(..bytes as usize / 2);
        result == 0 && (actual == Some(with_bg.as_slice()) || actual == Some(bare.as_slice()))
    }

    pub fn launch_at_login(enable: bool) -> io::Result<()> {
        let mut cmd = Command::new("reg.exe");
        let key = format!(r"HKCU\{RUN_KEY}");
        if enable {
            let mut quoted = std::ffi::OsString::from("\"");
            quoted.push(std::env::current_exe()?);
            quoted.push("\" --background");
            cmd.args(["add", &key, "/v", "Meantime", "/t", "REG_SZ", "/d"])
                .arg(quoted);
        } else {
            cmd.args(["delete", &key, "/v", "Meantime"]);
        }
        let result = cmd.arg("/f").creation_flags(0x08000000).output()?;
        if result.status.success() {
            Ok(())
        } else {
            Err(io::Error::other(
                String::from_utf8_lossy(&result.stderr).trim().to_owned(),
            ))
        }
    }
}

#[cfg(test)]
mod shortcut_tests {
    use super::*;

    #[test]
    fn shortcut_recorder_requires_modifier_and_formats_windows_label() {
        assert_eq!(combo_from_egui_key(Key::M, Modifiers::NONE), None);
        assert_eq!(combo_from_egui_key(Key::M, Modifiers::SHIFT), None);
        let c = combo_from_egui_key(Key::M, Modifiers::CTRL | Modifiers::ALT).unwrap();
        assert_eq!(c.vk, 0x4D);
        assert_eq!(c.modifiers, KeyCombo::MOD_CONTROL | KeyCombo::MOD_ALT);
        assert_eq!(c.label, "Ctrl+Alt+M");

        let win_ctrl = combo_from_key_and_flags(Key::M, true, false, false, true).unwrap();
        assert_eq!(
            win_ctrl.modifiers,
            KeyCombo::MOD_CONTROL | KeyCombo::MOD_WIN
        );
        assert_eq!(win_ctrl.label, "Ctrl+Win+M");

        let win_only = combo_from_key_and_flags(Key::T, false, true, false, true).unwrap();
        assert_eq!(win_only.modifiers, KeyCombo::MOD_ALT | KeyCombo::MOD_WIN);
        assert_eq!(win_only.label, "Alt+Win+T");
    }
}
