A beta update of Meantime, a menu bar timer that logs billable time to [Freshbos](https://github.com/wesbos/freshbos).

**Shortcuts start blank now.** 0.5.0 set ⌃⌥⌘M for you, which could take that combination from another app. Meantime now has no global shortcut until you set one, and the ⌃⌥⌘M that 0.5.0 saved is removed when 0.5.1 opens. To set a shortcut, click the gear icon for Settings, choose **Set** beside **Open timer panel** or **Start or pause timer**, and press the keys you want. **Change** records a new one and **Clear** removes it.

- Two shortcuts: one opens the timer panel, the other starts or pauses the current timer. When the menu bar icon is hidden, the panel shortcut opens the window.
- Shortcuts you record show the keys you pressed: ⇧⌘7 rather than ⇧⌘&, and function keys, arrows, Home, End, Page Up, Page Down and both Delete keys show their own names or symbols. A shortcut recorded in 0.5.0 keeps its old label: to refresh it, choose **Clear**, then **Set**, and press the keys again.
- Recording a combination that Meantime already uses now says which shortcut has it, instead of leaving the recorder stuck. A shortcut that can't be registered when Meantime opens is named in the message.
- Rounding on push starts from the whole seconds the clock shows: with **Round on push** at **15 minutes** and **Always up**, a timer paused at 0:15:00 pushes 0:15, not 0:30, and a timer at 0:00:00 pushes nothing.
- Pasting a long number into a paused timer's hours, minutes or seconds stops at that field's limit (999 hours, 59 minutes, 59 seconds), and the field shows it.
- The token hint points to Freshbos's **Settings → AI Assistants & MCP → Personal Access Tokens**.

**Install:** download `Meantime-0.5.1.dmg` below, open it and drag Meantime to Applications. When macOS asks whether to open an app downloaded from the internet, choose **Open**. If you have 0.5.0, choose **Check for Updates…** from the clock's right-click menu or the Meantime menu instead. To connect Freshbos, see the [README](https://github.com/tommyent/meantime#connect-freshbos).

macOS 26 or later, Apple silicon.

Meantime offers to check for new betas by itself. To check now, choose **Check for Updates…** from the clock's right-click menu or the Meantime menu.
