//! Persistent storage under `%APPDATA%\Meantime` on Windows (or `MEANTIME_DATA_DIR`,
//! or `~/.local/share/meantime-windows-dev` on macOS/Linux dev runs).

use crate::json::Json;
use crate::model::{Catalog, PersistedState, new_timer_id};
use crate::time::LocalClock;
use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

pub fn data_dir() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("MEANTIME_DATA_DIR").filter(|d| !d.is_empty()) {
        return Some(PathBuf::from(dir));
    }
    if cfg!(windows) {
        std::env::var_os("APPDATA")
            .filter(|d| !d.is_empty())
            .map(|d| PathBuf::from(d).join("Meantime"))
    } else {
        std::env::home_dir().map(|h| h.join(".local/share/meantime-windows-dev"))
    }
}

/// Atomic temp-file write + rename with brief Windows retry on sharing violation / access denied.
pub fn write_atomic(path: &Path, data: &[u8]) -> io::Result<()> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static N: AtomicU64 = AtomicU64::new(0);
    let dir = path
        .parent()
        .ok_or_else(|| io::Error::other("no parent folder"))?;
    fs::create_dir_all(dir)?;
    let name = path
        .file_name()
        .ok_or_else(|| io::Error::other("no file name"))?
        .to_string_lossy();
    let tmp = dir.join(format!(
        ".{name}.{}-{}.tmp",
        std::process::id(),
        N.fetch_add(1, Ordering::Relaxed)
    ));
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let result = (|| {
        let mut f = options.open(&tmp)?;
        f.write_all(data)?;
        f.sync_all()?;
        drop(f);
        rename_over(&tmp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

fn retrying<T>(mut op: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    let mut tries = 0;
    loop {
        match op() {
            Err(e) if cfg!(windows) && matches!(e.raw_os_error(), Some(5 | 32)) && tries < 20 => {
                tries += 1;
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            other => return other,
        }
    }
}

fn rename_over(from: &Path, to: &Path) -> io::Result<()> {
    retrying(|| fs::rename(from, to))
}

pub enum StateLoad {
    Loaded(Box<PersistedState>),
    Missing,
    CorruptBackedUp,
    Failed(String),
}

pub fn load_state(dir: &Path, now: SystemTime, clock: &dyn LocalClock) -> StateLoad {
    let path = dir.join("state.json");
    let bytes = match retrying(|| fs::read(&path)) {
        Ok(b) => b,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return StateLoad::Missing,
        Err(e) => {
            return StateLoad::Failed(format!(
                "Couldn't read or preserve state.json. Meantime won't overwrite it. Fix disk access, then reopen Meantime. {e}"
            ));
        }
    };
    if let Ok(json) = Json::parse_bytes(&bytes)
        && let Some(state) = PersistedState::from_json(&json, now, clock)
    {
        return StateLoad::Loaded(Box::new(state));
    }
    let backup = dir.join(format!("state.json.corrupt-{}", new_timer_id()));
    match rename_over(&path, &backup) {
        Ok(()) => StateLoad::CorruptBackedUp,
        Err(e) => StateLoad::Failed(format!(
            "Couldn't read or preserve state.json. Meantime won't overwrite it. Fix disk access, then reopen Meantime. {e}"
        )),
    }
}

pub fn save_state(dir: &Path, state: &PersistedState) -> io::Result<()> {
    write_atomic(
        &dir.join("state.json"),
        state.to_json().to_pretty().as_bytes(),
    )
}

pub fn load_catalog(dir: &Path) -> Catalog {
    let path = dir.join("catalog.json");
    let Ok(bytes) = retrying(|| fs::read(&path)) else {
        return Catalog::default();
    };
    let Ok(json) = Json::parse_bytes(&bytes) else {
        return Catalog::default();
    };
    Catalog::from_json(&json)
}

pub fn save_catalog(dir: &Path, catalog: &Catalog) -> io::Result<()> {
    write_atomic(
        &dir.join("catalog.json"),
        catalog.to_json().to_pretty().as_bytes(),
    )
}

/// Single-instance lock file in `data_dir`.
pub struct RunningGuard {
    _lock: File,
}

impl RunningGuard {
    pub fn acquire(dir: &Path) -> io::Result<Option<Self>> {
        fs::create_dir_all(dir)?;
        let lock = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(dir.join("running.lock"))?;
        match lock.try_lock() {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => return Ok(None),
            Err(TryLockError::Error(e)) => return Err(e),
        }
        // Clean up any leftover atomic-write temp files from a killed previous run.
        if let Ok(entries) = fs::read_dir(dir) {
            for entry in entries.flatten() {
                let name = entry.file_name();
                let name = name.to_string_lossy();
                if name.starts_with('.') && name.ends_with(".tmp") {
                    let _ = fs::remove_file(entry.path());
                }
            }
        }
        Ok(Some(Self { _lock: lock }))
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::model::{ColorMode, KeyCombo, RoundDirection, TimerDraft};
    use crate::time::{FixedClock, try_from_unix};

    pub struct TempDir(pub PathBuf);

    impl TempDir {
        pub fn new(tag: &str) -> Self {
            use std::sync::atomic::{AtomicU32, Ordering};
            static N: AtomicU32 = AtomicU32::new(0);
            let dir = std::env::temp_dir().join(format!(
                "meantime-core-test-{tag}-{}-{}",
                std::process::id(),
                N.fetch_add(1, Ordering::Relaxed)
            ));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn state_round_trips_and_corrupt_state_is_backed_up() {
        let dir = TempDir::new("state");
        let clock = FixedClock {
            offset_secs: -5 * 3600,
        };
        let now = try_from_unix(1_766_000_000.0).unwrap();

        assert!(matches!(
            load_state(&dir.0, now, &clock),
            StateLoad::Missing
        ));

        let mut live = TimerDraft::new(now, &clock);
        live.accumulated = 1234.0;
        live.note = "Working on port".into();
        let state = PersistedState {
            live,
            recents: vec![],
            last_pushed: None,
            idle_minutes: 10,
            round_minutes: 15,
            round_direction: RoundDirection::Up,
            push_log: vec![],
            current_index: 0,
            color_mode: ColorMode::Dark,
            panel_shortcut: Some(KeyCombo {
                vk: 0x4D,
                modifiers: KeyCombo::MOD_CONTROL | KeyCombo::MOD_ALT,
                label: "Ctrl+Alt+M".into(),
            }),
            toggle_shortcut: None,
        };
        save_state(&dir.0, &state).unwrap();
        match load_state(&dir.0, now, &clock) {
            StateLoad::Loaded(loaded) => {
                assert_eq!(loaded.idle_minutes, 10);
                assert_eq!(loaded.round_minutes, 15);
                assert_eq!(loaded.round_direction, RoundDirection::Up);
                assert_eq!(loaded.color_mode, ColorMode::Dark);
                assert_eq!(loaded.live.note, "Working on port");
                assert_eq!(
                    loaded.panel_shortcut.as_ref().map(|s| s.label.as_str()),
                    Some("Ctrl+Alt+M")
                );
                assert!(loaded.toggle_shortcut.is_none());
            }
            _ => panic!("expected loaded state"),
        }

        fs::write(dir.0.join("state.json"), "{corrupt").unwrap();
        assert!(matches!(
            load_state(&dir.0, now, &clock),
            StateLoad::CorruptBackedUp
        ));
        let backups = fs::read_dir(&dir.0)
            .unwrap()
            .flatten()
            .filter(|e| {
                e.file_name()
                    .to_string_lossy()
                    .starts_with("state.json.corrupt-")
            })
            .count();
        assert_eq!(backups, 1);
    }

    #[test]
    fn running_guard_prevents_second_instance() {
        let dir = TempDir::new("lock");
        let g = RunningGuard::acquire(&dir.0)
            .unwrap()
            .expect("first acquires");
        assert!(
            RunningGuard::acquire(&dir.0).unwrap().is_none(),
            "second blocked"
        );
        drop(g);
        assert!(
            RunningGuard::acquire(&dir.0).unwrap().is_some(),
            "reacquires after drop"
        );
    }
}
