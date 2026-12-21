# Meantime for Windows

The Windows version of [Meantime](../README.md): a lightweight notification-area timer that logs billable time to [Freshbos](https://github.com/wesbos/freshbos).

<p align="center"><img src="../docs/images/windows-panel-light.png" width="380" alt="Meantime's timer panel on Windows 11 in Light mode"> <img src="../docs/images/windows-window-dark.png" width="380" alt="The full Meantime window on Windows 11 in Dark mode"></p>

Meantime for Windows is an unsigned beta and does not check for updates yet.

Windows 10 or later. x64 or ARM64.

## What it does

- **Multiple task timers.** Run one timer per task, each with a client, project, optional service, billable toggle, entry date, and multi-line notes. Switching to another timer pauses the running one.
- **Notification-area icon.** Click the Meantime pie icon beside the clock for the compact timer panel. Right-click it for **Start timer** / **Pause timer**, live summary lines, **Open Meantime**, and **Quit Meantime**.
- **Global shortcuts.** Open the timer panel, or start and pause the current timer, from any app with shortcuts you record in Settings (both start blank by default).
- **Push to Freshbos.** Log time to the nearest minute. Set billing increments in Freshbos.
- **Idle warning.** Get a warning when you have been idle with a timer running, and choose whether to keep the time or roll back the idle stretch.
- **Today's summary.** See what you have pushed today under the title and beside each timer row.
- **Appearance and startup.** Choose System, Light, or Dark mode, and optionally turn on **Launch at login**.

## Run it

1. On the [Releases page](https://github.com/tommyent/meantime/releases/tag/windows-v0.1.2), download the Setup file. Its name ends in `-Setup.exe`, and it is the same file for x64 and ARM64.<!-- Update this tag with the next Windows release. -->
2. Open it and choose **Install**. When it is done, open Meantime from the Start menu.
3. Closing the Meantime window keeps Meantime running in the notification area (click the **^** beside the clock if Windows hides it).

To quit, right-click the notification-area icon and choose **Quit Meantime** (or press **Ctrl+Q** in the window).

Setup installs Meantime for your Windows user in `%LOCALAPPDATA%\Programs\Meantime` and does not ask for an administrator. It adds a Start menu shortcut and an entry in Windows' list of installed apps, with no desktop icon and no `PATH` entry. Installing over an older copy closes a running Meantime first.

**Without Setup.** A release also includes a zip for x64 and one for ARM64. Unzip one and open `meantime.exe`.

### If Windows stops it

If Windows shows "Windows protected your PC", choose **Run anyway**: that is what [Microsoft's SmartScreen guide](https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/smartscreen-reputation) gives for an unsigned download. On Windows 11, Smart App Control can block an unsigned app; **Settings > Windows Security > App and Browser Control** shows whether it is on ([Microsoft's Smart App Control overview](https://learn.microsoft.com/en-us/windows/apps/develop/smart-app-control/overview)).

### Remove it

Uninstall Meantime from Windows' list of installed apps. That closes Meantime if it is running and removes the program, the Start menu shortcut, and the **Launch at login** registry value.

If you used a zip: turn off **Launch at login** in Settings if you turned it on, quit Meantime, and delete the folder you unzipped.

Either way, your timers and connection data stay in `%APPDATA%\Meantime` (or the folder `MEANTIME_DATA_DIR` names) for you to delete if you no longer want them.

## Use it

- **Click the tray icon** for the compact timer panel. **Right-click** it for Start/Pause, live info lines, Open Meantime, and Quit.
- **Open the full window** with the window button at the top of the panel, or **Open Meantime** in the tray menu.
- **Set the time by hand:** pause the timer, then click the hours, minutes, or seconds digits and type.
- **Start a new timer** with **Ctrl+N** or the **+** next to **Timers**. It pauses the current one and keeps it in the list. Switch between timers with **Ctrl+]** / **Ctrl+[** or by clicking a row.
- **Push** with the **Push** button or **Ctrl+Enter**. The line under the clock shows the time Meantime will send. Timers under 30 seconds are too short to push. Pushing while running resets to zero and keeps timing; pushing while paused resets to zero and stays paused.
- **Check before retrying** if Freshbos may already have saved an entry. A push confirmation closes when you switch timers or submit the same timer from another view.
- **Delete a timer** to remove it locally. The question updates if you push from the other view and closes if the timer is gone. Deleting a timer leaves saved Freshbos entries intact.
- **Pick the entry date** next to **Billable**; it starts as today and prevents future dates.

## Billing after an upgrade

Meantime ignores its old 15- and 30-minute rounding settings. In Freshbos, open **Settings → Time Tracking → Time Rounding** and choose an interval under **Round billable time**. This applies to uninvoiced billable time, including entries made outside Meantime. For example, a 16-minute entry on an hourly project stays at 16 minutes in the log and bills as 30 with a 15-minute interval.

## Settings

Open Settings with the gear icon in the panel or the window.

- **Freshbos:** your Freshbos address and personal access token (see below).
- **Timer:** idle warning minutes (0 turns it off), global shortcuts for opening the panel and starting or pausing the timer, and **Launch at login**.
- **Appearance:** Mode (**System**, **Light**, or **Dark**).

<p align="center"><img src="../docs/images/windows-settings-light.png" width="420" alt="Meantime Settings in the Windows app preview in Light mode"></p>

## Connect Freshbos

1. In Freshbos, open **Settings → AI Assistants & MCP → Personal Access Tokens** and choose **Create token**. Copy the token; it starts with `fbos_`.
2. Open Meantime, click the gear icon for **Settings**, and enter your Freshbos address and the token.
3. Choose **Connect**. Meantime verifies the token and pulls your clients, projects, and services; the down-arrow button in the toolbar refreshes them later.

The address must use `https://`, except `http://localhost` for a Freshbos running on your own PC.

## What it keeps on your PC

Meantime stores its files in `%APPDATA%\Meantime` (or `MEANTIME_DATA_DIR` if set):

- `state.json` — your timers, settings, shortcuts, and push history. If `state.json` is unreadable JSON, Meantime moves it aside as `state.json.corrupt-…` before starting fresh; if disk access fails, it refuses to overwrite it.
- `catalog.json` — cached clients, projects, and services from the last Pull.
- `auth.json` — your Freshbos address, business name, and personal access token. On Windows, the token is encrypted at rest for your Windows user account using Windows DPAPI (`CryptProtectData`).
- `running.lock` — single-instance lock file.

Outside that folder, turning on **Launch at login** adds a value named `Meantime` under `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`, and turning it off removes it.

## Build and test from source

The code is a Rust workspace in this folder: `core` (timer logic, Freshbos client, DPAPI secrets, storage) and `app` (`meantime.exe`, built on egui).

On Windows you need Rust 1.95 or later with its MSVC toolchain, and Visual Studio Build Tools with the C++ tools and a Windows SDK.

```powershell
cd windows
cargo build --release --locked
cargo test --locked --workspace
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo fmt --check
```

The executable lands in `target\release\meantime.exe`. Run Cargo from inside `windows` and leave `RUSTFLAGS` unset so `.cargo/config.toml` links the C runtime statically (`+crt-static`).

On macOS, you can run tests, Clippy, and a Windows type check:

```sh
rustup target add x86_64-pc-windows-msvc
cargo check --locked --target x86_64-pc-windows-msvc --workspace --all-targets
```

### Made-up data

Set `MEANTIME_STUB=typical` (or `idle`, `empty`, `disconnected`) to run the app with made-up data without network calls or disk writes. Off Windows, the app runs in stub mode by default unless `MEANTIME_LIVE=1` is set. Set `MEANTIME_PREVIEW=panel` (or `window`, `settings`, `idle`, `notes`) alongside `MEANTIME_STUB` to open a specific view and steer it from stdin (`light`, `dark`, `system`, `panel`, `window`, `settings`, `idle`, `notes`, `done`).

### Third-party notices

[THIRD-PARTY-NOTICES.txt](THIRD-PARTY-NOTICES.txt) holds the licence notices of the crates built into `meantime.exe` and of the fonts egui embeds. A download of the program carries it beside Rust's `COPYRIGHT-library.html` from the toolchain that built it. After a change to `Cargo.lock`, regenerate it with Python 3:

```sh
python3 tools/third-party-notices.py
```

`--check` verifies the file without rewriting it; `--offline` uses only cached crates.
