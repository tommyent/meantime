# Meantime

A menu-bar timer for macOS that logs billable time to [Freshbos](https://github.com/wesbos/freshbos).

- Run one timer per task, each with a client, project, optional service and notes. Switching to another timer pauses the running one.
- Start and pause the current timer with a global shortcut (⌃⌥⌘M by default, changeable in Settings).
- Push a timer's time to Freshbos as a time entry, optionally rounded to 15 or 30 minutes (up, down or to the nearest).
- Get a warning when you've been idle with a timer running, and remove the idle time.
- Launch at login, if you turn it on in Settings.

macOS 26 or later.

## Build

Building needs Xcode 26 or later (the full Xcode, not only the Command Line Tools).

```sh
./build.sh
```

This runs the app's self-checks and regression tests, then builds `build/Meantime.app`.

## Connect Freshbos

1. In Freshbos, open **Settings → API & MCP Server** and choose **Create token**. Copy the token; it starts with `fbos_`.
2. Open Meantime from its menu-bar item, click the gear for Settings, and enter your Freshbos address and the token.
3. Choose **Connect**. Meantime loads your clients, projects and services; **Pull from Freshbos** in the toolbar refreshes them later.

The address must use https, except `http://localhost` for a Freshbos running on your own Mac.
