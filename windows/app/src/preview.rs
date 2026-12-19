//! Stub & preview fixture support (`MEANTIME_STUB`, `MEANTIME_PREVIEW`), following Pulse's pattern.

use meantime_core::{ColorMode, StubScenario};
use std::ffi::OsStr;
use std::io::BufRead;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PreviewView {
    Window,
    Panel,
    Settings,
    Idle,
    Notes,
}

impl PreviewView {
    pub fn from_name(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "window" => Some(Self::Window),
            "panel" => Some(Self::Panel),
            "settings" => Some(Self::Settings),
            "idle" => Some(Self::Idle),
            "notes" => Some(Self::Notes),
            _ => None,
        }
    }

    pub fn requested() -> Option<Self> {
        let _stub = std::env::var_os("MEANTIME_STUB")?;
        let raw = std::env::var_os("MEANTIME_PREVIEW")?;
        Self::from_name(raw.to_str()?)
    }
}

pub fn stub_scenario(
    is_windows: bool,
    choice: Option<&OsStr>,
    live_override: bool,
) -> Option<StubScenario> {
    if choice.is_none() && (is_windows || live_override) {
        return None;
    }
    Some(
        choice
            .and_then(|v| v.to_str())
            .and_then(StubScenario::from_name)
            .unwrap_or(StubScenario::Typical),
    )
}

#[derive(Clone, Copy, Debug)]
pub enum PreviewCommand {
    View(PreviewView),
    Mode(ColorMode),
    Done,
}

pub fn spawn_stdin_controller(send: impl Fn(PreviewCommand) + Send + 'static) {
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines().map_while(Result::ok) {
            match line.trim().to_ascii_lowercase().as_str() {
                "light" => send(PreviewCommand::Mode(ColorMode::Light)),
                "dark" => send(PreviewCommand::Mode(ColorMode::Dark)),
                "system" => send(PreviewCommand::Mode(ColorMode::System)),
                "done" => {
                    send(PreviewCommand::Done);
                    break;
                }
                other => {
                    if let Some(view) = PreviewView::from_name(other) {
                        send(PreviewCommand::View(view));
                    }
                }
            }
        }
    });
}
