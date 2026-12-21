<img src="docs/images/icon.png" width="96" alt="Meantime's icon: a pie of slate, sand and rust set into a cream paper tile">

# Meantime

A menu bar and notification-area timer for macOS and Windows that logs billable time to [Freshbos](https://github.com/wesbos/freshbos).

<p align="center"><img src="docs/images/panel-glass-light.jpg" width="460" alt="Meantime's timer panel under the macOS menu bar clock, with a running timer for Northwind Studio and two paused timers"></p>

Download Meantime from Releases: [macOS](https://github.com/tommyent/meantime/releases/latest) or [Windows](https://github.com/tommyent/meantime/releases/tag/windows-v0.1.2).<!-- Update the Windows tag with the next Windows release. -->

- **macOS (beta):** macOS 26 or later, Apple silicon.
- **Windows (unsigned beta):** Windows 10 or later, x64 or ARM64 — see [windows/README.md](windows/README.md) for Windows setup and details.

**Upgrading from an earlier beta?** Meantime now logs time to the nearest minute and ignores old rounding settings. In Freshbos, open **Settings → Time Tracking → Time Rounding** and choose an interval under **Round billable time**. This applies to uninvoiced billable time, including entries made outside Meantime. For example, a 16-minute entry on an hourly project stays at 16 minutes in the log and bills as 30 with a 15-minute interval.

## What it does

- Run one timer per task, each with a client, project, optional service and notes. Switching to another timer pauses the running one.
- Start or pause the current timer, or open the timer panel, from any app with shortcuts you set in Settings.
- Log time to the nearest minute. Set billing increments in Freshbos.
- Get a warning when you've been idle with a timer running, and remove the idle time.
- See what you've pushed today under the title.
- Choose a Glass or Solid look on macOS (Solid on Windows), and light, dark or your system's own setting.
- Launch at login, if you turn it on in Settings.

<p align="center"><img src="docs/images/window-glass-light.jpg" width="380" alt="The full Meantime window on macOS in Glass, light"> <img src="docs/images/window-solid-dark.png" width="380" alt="The full Meantime window on macOS in Solid, dark"></p>

## Windows

Meantime for Windows is an unsigned beta (no automatic updates yet) with the same timers, Freshbos push, idle warning, global shortcuts, Light/Dark/System mode, and Launch at login, living in the Windows notification area.

<p align="center"><img src="docs/images/windows-panel-light.png" width="380" alt="Meantime's timer panel on Windows 11 in Light mode"> <img src="docs/images/windows-window-dark.png" width="380" alt="The full Meantime window on Windows 11 in Dark mode"></p>

1. Download the per-user Setup file (`Meantime-Windows-…-Setup.exe`, one installer for x64 and ARM64) or a zip from [Releases](https://github.com/tommyent/meantime/releases/tag/windows-v0.1.2).<!-- Update this tag with the next Windows release. -->
2. Run Setup and open Meantime from the Start menu. Closing the window keeps Meantime running in the notification area.

See [windows/README.md](windows/README.md) for SmartScreen guidance, Windows shortcuts, data layout, and building from source.

## Install on macOS

1. Download the Meantime disk image (`.dmg`) from [Releases](https://github.com/tommyent/meantime/releases/latest).
2. Open it and drag Meantime to Applications.
3. Open Meantime from Applications. When macOS asks whether to open an app downloaded from the internet, choose **Open**.

Meantime lives in the menu bar as a clock. It has no Dock icon until you open its window.

Meantime offers to check for updates by itself. To check now, choose **Check for Updates…** from the clock's right-click menu or the Meantime menu.

## Use it on macOS

- **Click the clock** for the timer panel. If the window has a confirmation or Settings open, Meantime brings that window forward. **Right-click** (or Control-click) it for a menu with Start or Pause, Open Meantime, Check for Updates… and Quit.
- **Open the full window** with the window button at the top of the panel.
- **Set the time by hand:** pause the timer, then click the hours, minutes or seconds and type.
- **Start a new timer** with ⌘N, or the + next to Timers. It pauses the current one and keeps it in the list.
- **Push** with the Push button or ⌘↩. The line under the clock shows the time Meantime will send. Timers under 30 seconds are too short to push.
- **Check before retrying** if Freshbos may already have saved an entry. Switching timers or starting a push closes any earlier push confirmation.
- **Pick the entry date** next to Billable; it starts as today.

## Settings

Open Settings with the gear in the panel or the window.

- **Freshbos:** your Freshbos address and token (see below).
- **Timer:** the idle warning, the shortcuts to open the timer panel and to start or pause the timer, and Launch at login.
- **Appearance:** Theme (Glass or Solid) for the window and the panel, and Mode (System, Light or Dark).

<p align="center"><img src="docs/images/panel-solid-dark.jpg" width="400" alt="The timer panel in Solid, dark"></p>

## Connect Freshbos

1. In Freshbos, open **Settings → AI Assistants & MCP → Personal Access Tokens** and choose **Create token**. Copy the token; it starts with `fbos_`.
2. Open Meantime from the menu bar clock (macOS) or notification area (Windows), click the gear for Settings, and enter your Freshbos address and the token.
3. Choose **Connect**. Meantime loads your clients, projects and services; **Pull from Freshbos** in the toolbar refreshes them later.

The address must use https, except `http://localhost` for a Freshbos running on your own computer.

## Build

Building needs Xcode 26 or later (the full Xcode, not only the Command Line Tools) on an Apple silicon Mac.

```sh
./build.sh
```

This runs the app's self-checks and regression tests, then builds `build/Meantime.app`.
