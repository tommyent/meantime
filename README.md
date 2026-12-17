# Meantime

A menu-bar timer for macOS that logs billable time to FreshBooks.

- Run one timer per task, each with a client, project, optional service and notes. Switching to another timer pauses the running one.
- Start and pause the current timer with a global shortcut (⌃⌥⌘M by default, changeable in Settings).
- Push a timer's time to FreshBooks as a time entry, optionally rounded to 15 or 30 minutes (up, down or to the nearest).
- Get a warning when you've been idle with a timer running, and remove the idle time.
- Launch at login, if you turn it on in Settings.

macOS 26 or later.

## Build

Building needs Xcode 26 or later (the full Xcode, not only the Command Line Tools).

```sh
./build.sh
```

This runs the app's self-checks and regression tests, then builds `build/Meantime.app`.

## Connect FreshBooks

1. In FreshBooks, create a developer app and set its Redirect URI to exactly `https://127.0.0.1:8744/oauth`.
2. In Meantime's Settings, enter the app's Client ID and Client Secret, then choose **Sign in with FreshBooks**.
3. Approve Meantime in the browser. When the browser lands on the redirect address, change `https` to `http` in the address bar and press Return, or paste the whole redirect URL into Settings and choose **Finish with pasted URL**.
4. Meantime then loads your clients and projects. **Pull from FreshBooks** refreshes them later.
