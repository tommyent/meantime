<img src="docs/images/icon.png" width="96" alt="Meantime's icon: a pie of slate, sand and rust set into a cream paper tile">

# Meantime

A menu bar timer for macOS that logs billable time to [Freshbos](https://github.com/wesbos/freshbos).

<p align="center"><img src="docs/images/panel-glass-light.jpg" width="460" alt="Meantime's timer panel under the menu bar clock, with a running timer for Northwind Studio and two paused timers"></p>

Meantime is in beta. Download it from [Releases](https://github.com/tommyent/meantime/releases).

macOS 26 or later, Apple silicon.

## What it does

- Run one timer per task, each with a client, project, optional service and notes. Switching to another timer pauses the running one.
- Open the timer panel, or start and pause the current timer, from any app with shortcuts you set in Settings.
- Push a timer's time to Freshbos as a time entry, optionally rounded to 15 or 30 minutes (up, down or to the nearest).
- Get a warning when you've been idle with a timer running, and remove the idle time.
- See what you've pushed today under the title.
- Choose a Glass or Solid look, and light, dark or your Mac's own setting.
- Launch at login, if you turn it on in Settings.

<p align="center"><img src="docs/images/window-glass-light.jpg" width="380" alt="The full Meantime window in Glass, light"> <img src="docs/images/window-solid-dark.png" width="380" alt="The full Meantime window in Solid, dark"></p>

## Install

1. Download the Meantime disk image (`.dmg`) from [Releases](https://github.com/tommyent/meantime/releases).
2. Open it and drag Meantime to Applications.
3. Open Meantime from Applications. When macOS asks whether to open an app downloaded from the internet, choose **Open**.

Meantime lives in the menu bar as a clock. It has no Dock icon until you open its window.

Meantime offers to check for updates by itself. To check now, choose **Check for Updates…** from the clock's right-click menu or the Meantime menu.

## Use it

- **Click the clock** for the timer panel. **Right-click** (or Control-click) it for a menu with Start or Pause, Open Meantime, Check for Updates… and Quit.
- **Open the full window** with the window button at the top of the panel.
- **Set the time by hand:** pause the timer, then click the hours, minutes or seconds and type.
- **Start a new timer** with ⌘N, or the + next to Timers. It pauses the current one and keeps it in the list.
- **Push** with the Push button or ⌘↩. The line under the clock says what will be pushed after rounding.
- **Pick the entry date** next to Billable; it starts as today.

## Settings

Open Settings with the gear in the panel or the window.

- **Freshbos:** your Freshbos address and token (see below).
- **Timer:** rounding on push (none, 15 or 30 minutes; nearest, always up or always down), the idle warning, the shortcuts to open the panel and to start or pause the timer, and Launch at login.
- **Appearance:** Theme (Glass or Solid) for the window and the panel, and Mode (System, Light or Dark).

<p align="center"><img src="docs/images/panel-solid-dark.jpg" width="400" alt="The timer panel in Solid, dark"></p>

## Connect Freshbos

1. In Freshbos, open **Settings → API & MCP Server** and choose **Create token**. Copy the token; it starts with `fbos_`.
2. Open Meantime from its menu bar clock, click the gear for Settings, and enter your Freshbos address and the token.
3. Choose **Connect**. Meantime loads your clients, projects and services; **Pull from Freshbos** in the toolbar refreshes them later.

The address must use https, except `http://localhost` for a Freshbos running on your own Mac.

## Build

Building needs Xcode 26 or later (the full Xcode, not only the Command Line Tools) on an Apple silicon Mac.

```sh
./build.sh
```

This runs the app's self-checks and regression tests, then builds `build/Meantime.app`.
