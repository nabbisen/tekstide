# Work order: RFC-083 T4's spike, can Tekstide follow the system's light or dark setting?

**Ordered 2026-12-24, by the reviewer.** T3 is complete (reviews 762 and 763). Read RFC-083's *T4*
first. **This is a spike: it measures and reports, and it ships nothing.** Its review request is
**764**. T4 itself is ordered from its findings.

## What is already known, read by me

- **No new dependency is needed.** `iced` 0.14 has:
  - `iced::system::theme()`, a `Task<theme::Mode>`;
  - `iced::system::theme_changes()`, a `Subscription<theme::Mode>`.

  `Mode` is `None`, `Light` or `Dark`. The `linux-theme-detection` feature that feeds them is one of
  `iced`'s defaults, and it is already in our build: `cargo tree -i iced_winit -e features` shows
  it, and `mundy` 0.2.3 is in `Cargo.lock`.
- **On Linux,** `iced_winit` (`lib.rs`, about line 526) asks `mundy` once at startup, blocking for
  up to **200 ms**, then listens for changes.
  - `mundy` (`src/freedesktop/mod.rs`) reads **only the desktop portal:** `Read` of
    `org.freedesktop.appearance` / `color-scheme` on `org.freedesktop.portal.Desktop`, at
    `/org/freedesktop/portal/desktop`, interface `org.freedesktop.portal.Settings`.
  - It follows the `SettingChanged` signal.
  - No preference gives `None`, and so, by reading, does no answer.
- **On macOS,** `iced_winit` takes `winit`'s `event_loop.system_theme()` at startup, and the
  window's `ThemeChanged` event after that.
- **This already runs in every Tekstide today, whatever `base` says,** because the feature is on. So
  T4 would add no new reading of the system, only a use for it. Confirm this (question 6).
- **Tekstide installs no logger,** so `iced`'s own `log::info!("System theme: …")` is not seen.

## The questions, each answered by a measurement

1. **What does `system::theme()` return at startup,** for each portal state?
   - no portal on the bus;
   - a portal that answers `0` (no preference), `1` (dark) or `2` (light);
   - a portal that does not have the `org.freedesktop.appearance` namespace.
2. **How long does startup wait** when there is no portal, and when the portal is slow: one that
   answers after 500 ms?
3. **A slow portal:** does the window start with `None`, then receive the real value later through
   `theme_changes()`? If so, after how long? This decides whether T4 could start in one theme and
   switch a moment later. That is a flash the user would see.
4. **A change while running:** a `SettingChanged` from light to dark, and back. Does
   `theme_changes()` deliver each one? Measure the time from the signal to the probe receiving it.
   RFC-083 asks for *"the same frame budget as `Ctrl+Alt+C`"*.
5. **The owner's real desktop, read only.** What does the portal say here, and what does the probe
   receive? Read it with the probe, and with
   `busctl --user call org.freedesktop.portal.Desktop /org/freedesktop/portal/desktop org.freedesktop.portal.Settings ReadOne ss org.freedesktop.appearance color-scheme`.
   **Change nothing.**
6. **Today's Tekstide, unchanged:** confirm that its startup already makes the same portal call.
   Use `dbus-monitor` on the private bus, around the real debug binary.
7. **macOS, by reading:**
   - What does `winit` 0.30 do for `system_theme()` and `ThemeChanged` on macOS?
   - When can it say nothing?
   - Can a GitHub macOS runner measure it? A runner is disposable, so
     `defaults write -g AppleInterfaceStyle Dark` is allowed there.

   **Propose the job; do not add one.**

## How, and what is forbidden

- **A probe program, never committed.**
  - Put it at `crates/tekstide/examples/t4_probe.rs`, so it builds against the workspace's own lock
    and target directory, not a second copy of `iced`.
  - At startup it runs `system::theme()` and subscribes to `theme_changes()`. It prints each
    `Mode` with a monotonic timestamp, and paints its window from the mode so a capture shows it.
  - Keep its source under `.git-exclude/release-evidence/t4-764/`, and delete the example before
    you commit anything. `git status` must show it gone.
- **A private session bus for every case but question 5:** `dbus-run-session`.
  - Run a fake portal on it, written however you like, that serves `Read` and `ReadOne` for the
    states in question 1, answers late for questions 2 and 3, and emits `SettingChanged` for
    question 4.
  - **Never run the fake portal on the owner's real session bus.** It would take the portal's name
    from every program on the desktop.
- **Never change the real desktop's setting.** No `gsettings set`, and no portal configuration.
  Question 5 is read only.
- **A nested niri for anything with a window,** as for every capture.
- **Every build and run through the heat guard.** A spike has no tests to gate, so report each
  run's duration and peak.

## What to deliver

1. **`rfcs/handoffs/083-t4-spike.md`, committed.** It is the only file this spike commits:
   - each question, with its measurement and the evidence's path;
   - what you did not measure, said as such;
   - **your recommendation for T4,** separate from the findings. It covers:
     - what `base = "system"` does with `None`;
     - whether a slow portal can be waited for, or must be followed;
     - how a change while running is applied;
     - what macOS needs.
2. **The review request, 764,** naming that file, the evidence, and `git status` empty after the
   probe is deleted.

**No product code, no test, no string and no documentation changes.** The book and the RFC are
mine, after the spike.
