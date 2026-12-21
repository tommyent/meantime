A beta update of Meantime, a menu bar timer that logs billable time to [Freshbos](https://github.com/wesbos/freshbos).

**Rounding to 15 or 30 minutes moves to Freshbos.** Meantime now logs time to the nearest whole minute and ignores the old **Round on push** setting. To bill in increments, open **Settings → Time Tracking → Time Rounding** in Freshbos and choose an increment under **Round billable time**. Freshbos rounds each uninvoiced billable entry up when it calculates hourly charges, including time entered outside Meantime. The logged time stays the same.

- The line under the clock shows the time Meantime will send. Timers under 30 seconds are too short to push.
- A push confirmation stays with its timer. If you switch timers, or push from the panel while a confirmation is open in the window, the confirmation closes, so it can't push another timer or the same time twice.
- While the window has a confirmation or Settings open, clicking the clock or using the panel shortcut brings that window forward instead of opening the panel.

**Install:** download `Meantime-0.5.2.dmg` below, open it and drag Meantime to Applications. When macOS asks whether to open an app downloaded from the internet, choose **Open**. If you have an earlier version, choose **Check for Updates…** from the clock's right-click menu or the Meantime menu instead. To connect Freshbos, see the [README](https://github.com/tommyent/meantime#connect-freshbos).

macOS 26 or later, Apple silicon.

Meantime offers to check for new betas by itself. To check now, choose **Check for Updates…** from the clock's right-click menu or the Meantime menu.
