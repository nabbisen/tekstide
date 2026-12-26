# RFC-083 T4's spike: can Tekstide follow the system's light or dark setting?

**Review 764. Measured 2026-12-24 by the implementation agent, on the owner's machine. A spike: it measures
and reports, and ships nothing.** Order: `rfcs/handoffs/rfc-083-t4-spike-work-order.md`. The findings come
first and the recommendation after them, kept apart on purpose.

**Short answer:** yes, with no new dependency, on Linux, and the setting arrives. **Three things the order did
not know change how T4 must be built**, found by measuring:

1. **At startup `iced` answers `None` before it answers the real mode,** on every run where the portal
   answers. `system::theme()` came back **55 ms (median) after the first view was built**, and the
   `theme_changes()` stream carries a **transient `None` just before the real mode**, in the same instant.
   So the first frame cannot know the mode, and `None` cannot be read as "the system has no preference".
2. **A slow or hung portal costs today's startup about 350 ms,** with no T4 at all (the first view is built
   at 615 ms against 261 ms). A portal that answers late is then **followed**: the real mode arrives as one
   `theme_changes()` event, within 6 ms of the portal's reply.
3. **On macOS, by reading, the system's change would never be delivered to Tekstide as it is built today,**
   because `iced` forces the window's own appearance from the program's `Theme`, and `winit` then ignores the
   system's. This is not measured (there is no Mac); the source is quoted below, and a job that would measure
   it is proposed.

## What was used

| Part | Version or place |
|---|---|
| `iced`, `iced_winit` | 0.14.0 (Cargo.lock); the default feature `linux-theme-detection` is on (`cargo tree -p tekstide -i iced_winit -e features` shows it) |
| `mundy` | 0.2.3, Linux only, reads the desktop portal |
| `winit` | 0.30.13 |
| compositor | `niri 26.04`, a **nested** one for every window; Wayland only (X11 not measured) |
| bus | `dbus-daemon 1.16.6`, a **private session bus** per case, from a config with **no service directory** (`.git-exclude/release-evidence/t4-764/src/nosvc.conf`), so nothing is D-Bus-activated on it (the system's own `session.conf` would start a real `xdg-desktop-portal`) |
| fake portal | `.git-exclude/release-evidence/t4-764/src/fake_portal.py` (PyGObject 3.58.2): `Read`, `ReadOne`, `ReadAll`, the `SettingChanged` signal; options for the state (0, 1, 2, or no such namespace), an answer delay, a hang, and signals at set times. **It refuses to start unless the bus is a private one** (`T4_PRIVATE_BUS=1` and an address not under `/run/user/`) |
| probe | `.git-exclude/release-evidence/t4-764/src/t4_probe.rs`, built from `crates/tekstide/examples/t4_probe.rs`, **which is deleted** (`git status --porcelain` is empty; the binary sha256 is in `logs/probe-sha256.txt`). A **debug** build, as the order's "real debug binary" implies |
| clocks | every probe line has `wall` (microseconds since the Unix epoch, the one clock the fake portal shares) and `+ms` (monotonic since `main`) |

The probe boots like Tekstide (`iced::application`, a `Theme` always returned, `.theme(fn)`), asks
`system::theme()` at boot, subscribes to `theme_changes()`, and paints from the last mode it was told (None
grey, Light white, Dark black): `shots/shot-none.png`, `shot-light.png`, `shot-dark.png`, all read and correct.
The probe also has a 100 ms tick (to exit on time); that is a small extra wake-up in every run.

## The findings, by question

### Question 1: what `system::theme()` returns at startup

Three runs per case (`logs/<case>-r1..3.probe.log`); *first view* is when `view` was first called, *answer*
is when the `system::theme()` task came back. Times are `+ms` from `main`.

| Portal state | `system::theme()` | `theme_changes()` events | first view (ms) | answer (ms) |
|---|---|---|---|---|
| **no portal on the bus** (a) | `None` | none | 277, 318, 206 | 716, 397, 256 |
| answers `0`, no preference (b) | `None` | none | 261, 247, 210 | 323, 309, 262 |
| answers `1`, dark (c) | **`Dark`** | `None`, then `Dark`, same instant | 331, 222, 211 | 396, 282, 260 |
| answers `2`, light (d) | **`Light`** | `None`, then `Light`, same instant | 202, 292, 193 | 262, 342, 245 |
| **no `org.freedesktop.appearance` namespace** (e), `Read` fails `NotFound` | `None` | none | 262, 334, 290 | 334, 418, 367 |

- **`None` means three different things** and the API does not say which: no portal, no namespace, and "no
  preference" are all `None`. A portal that has not answered yet is a fourth (question 3).
- **In every dark or light case the first view was built with `None`**: the answer came 49 to 66 ms later
  (median **55 ms**, six runs of c and d). The first frame is therefore built before the mode is known.
- **The pair `None`, then the mode** (c, d, and the fast slow-portal case f). It is how `iced_winit` works,
  read in `iced_winit-0.14.0/src/lib.rs`: at window creation it compares its system mode with
  `window.theme()`, which on Wayland is `None` (`winit-0.30.13`'s Wayland window has no theme of its own), and
  broadcasts the difference (`None`) before the portal stream's own first value (`Dark`) arrives. In the logs
  the two events and the task reply are within 0.2 ms of each other, in that order, **and the task reply is
  last and equals the final state**. No frame was built between them (`view-for-mode None` appears once, at
  the first view). **Checked by script over all 40 startup runs** (series, real bus, screenshots, the
  color-scheme-only case): in none did the last `theme_changes()` before the reply differ from the reply, and
  in none was a `None` frame built more than once.
- **The portal is read three times at startup, plus once by the window decorations** (fake portal's log, and
  the same four calls in the real binary, question 6): `Read(org.freedesktop.appearance, color-scheme)` three
  times, and `Read(org.gnome.desktop.wm.preferences, button-layout)` once (the Wayland window frame's button
  order; the fake answered `NotFound`).

### Question 2: how long does startup wait?

First view, over all runs of each group (`logs/series-startup.log`, `analyze.py`):

| Group | runs | first view, median (min to max) |
|---|---|---|
| no portal, or a portal that answers at once (a to e) | 15 | **261 ms** (193 to 334) |
| every read delayed 150, 300, 500 or 1500 ms (f to i) | 12 | **615 ms** (575 to 675) |
| only the `color-scheme` read delayed 500 ms (m) | 2 | 514 ms (505 to 524) |
| a portal that never answers (j) | 1 | 616 ms |

- **No portal costs nothing:** the `Read` fails at once.
- **A slow or hung portal costs about 350 ms,** and the cost does not grow with the delay (150 ms and 1500 ms
  are alike). `iced_winit` blocks for **at most 200 ms** (`mundy::Preferences::once_blocking(..,
  Duration::from_millis(200))`, `lib.rs` line 544). Of the 350 ms, delaying **only** the color-scheme read
  accounts for about 250 ms (m: 514 against 261), so the other ~100 ms comes from the portal's other reads
  being late too (the decorations' `button-layout`); I did not separate it further.
- **This is today's behavior for every Tekstide user whose portal is slow or hung,** with or without T4.

### Question 3: a slow portal, and the flash

| Portal answers after | `system::theme()` | when the real mode arrives | events |
|---|---|---|---|
| 150 ms (f) | `Dark` (inside the 200 ms) | at the first answer, ~+690 ms | `None`, `Dark`, same instant |
| 300 ms, 500 ms (g, h) | `Dark` | ~+650 to 710 ms | `Dark` only |
| **1500 ms (i)** | **`None`** | **`theme_changes()` `Dark` at +1508 ms** (the portal replied at +1502 ms) | `Dark` only |
| never (j) | `None` | never in 8 s | none |

**Yes: a slow enough portal makes the window start with `None` and switch later,** as one `theme_changes()`
event within about 6 ms of the portal's reply. For the 1500 ms portal that is a switch **1.5 s after start**,
which a user would see. The 200 ms cap is why 300 and 500 ms portals do not show it: their answers arrive
before the first events are handled, so the first answer the app gets is already the mode (g, h).

### Question 4: a change while running

`logs/k-change-r1`, `k-change-r2` (8 signals each: Dark, Light, Dark, Light, Dark, Light, **`0`**, Light) and
`l-slow500-then-change` (2). `analyze_change.py` subtracts the fake portal's emission time from the probe's
time on the same clock.

- **18 of 18 signals were delivered,** each as one `theme_changes()` event with the mode emitted, including
  the change **to `0`, which arrives as `None`.**
- **Signal to `theme_changes()` received: min 0.39 ms, median 0.59 ms, max 4.82 ms** (16 runs of k). Signal
  to the **`view` call for the new mode: median 0.65 ms, max 4.86 ms.** The 3.8 to 4.9 ms values are all in
  run r2 (the machine was busier); r1's are 0.4 to 0.9 ms.
- **Not measured: the presented frame.** The probe's view is trivial; Tekstide's own view cost is a different
  number, and `Ctrl+Alt+C`'s budget is measured elsewhere. What this shows is that **the system's signal is
  not the slow part: under 5 ms from the bus to an `update`.** T4's cost is then what applying a theme costs
  after `Ctrl+Alt+C`, which is the same path.

### Question 5: the owner's real desktop, read only

- `busctl --user call … Read` and `ReadOne` (`logs/q5-real-busctl.txt`): **`u 1` (dark)** (`Read` as `v v u
  1`, a variant inside a variant, as `mundy`'s comment says). The name is owned by `xdg-desktop-portal.service`
  (pid 1736 then).
- The probe on the real bus, in the nested niri (`logs/q5-real-r1`, `r2`): first view `None` at +218 and
  +202 ms; `theme_changes()` `None`, `Dark` and `system::theme()` `Dark` at +278 and +250 ms. **Identical to
  the fake portal's dark case.** Nothing was written to the real bus; no setting was changed, and the fake
  portal was never started on it.

### Question 6: today's Tekstide already makes the same portal call

The real debug binary (`target/debug/tekstide`, sha256 in `logs/q6-binary-sha256.txt`) on a private bus
with the fake portal and `dbus-monitor` (`logs/q6.monitor.log`, `q6.fake.log`): **the same four `Read` calls
as the probe, from four connections** (`Read org.freedesktop.appearance color-scheme` ×3, then `Read
org.gnome.desktop.wm.preferences button-layout`). **Confirmed: T4 would add no new reading of the system.**
In both, one other connection asks `org.gtk.vfs.Daemon` (`MountTracker.ListMountableInfo`) after a
`StartServiceByName`; it is in the probe too, so it is from the graphics or theme stack and not Tekstide.
The binary is the one built for review 763's captures (23:32 on 2026-12-23); only `iced` matters here and
its features have not changed.

### Question 7: macOS, by reading `winit` 0.30.13 and `iced_winit` 0.14.0

- **Startup:** `iced_winit` on macOS takes `event_loop.system_theme()` once (`lib.rs`: the oneshot sent in
  `resumed`). `winit`'s macOS `system_theme()` returns the application's `effectiveAppearance` mapped to
  `Light` or `Dark` (`platform_impl/macos/event_loop.rs` line 110), and `Light` if the OS lacks the selector.
  **It never says "nothing":** on macOS `None` does not arise at startup. (The appearance is matched to `Aqua` or
  the dark name; a contrast variant is not reported as such.)
- **A change:** `winit` observes the window's `effectiveAppearance` (KVO, `window_delegate.rs` line 751) and
  queues `ThemeChanged` only if the theme actually changed in its terms **and the window has no appearance of
  its own** (line 464: `if self.window().appearance().is_some() { return; }`).
- **And `iced` sets one.** At window creation and whenever the program's theme mode changes, `iced_winit`
  calls `window.set_theme(conversion::window_theme(mode))` (`lib.rs` after `window_manager.insert`;
  `window/state.rs` `synchronize`, non-Linux branch), with the mode of the **program's `Theme`**
  (`Theme::mode()`: always `Light` or `Dark`). **Tekstide always returns a `Theme`** (`main.rs`:
  `.theme(shell::State::iced_theme)`, T0 slice B), so on macOS the window's appearance is forced, `winit`
  ignores the system's change, and `theme_changes()` would not fire. `window.theme()` too would return the
  forced one. **This is by reading and unconfirmed on a Mac.**
- **The way out, by reading:** `iced`'s `ThemeFn` accepts `Into<Option<Theme>>` (`iced-0.14.0/src/application.rs`
  line 647), and a `None` theme gives `Mode::None`, which `window_theme` maps to no appearance. So **when
  `base = "system"`, the application's theme function could return `None`,** the window would not be forced,
  and `ThemeChanged` would flow. Then Tekstide must paint from its own state and not from `iced`'s theme (it
  does already: the T0 roles). Untested.
- **A GitHub macOS runner has a GUI session:** the existing `macos-measurement` job launches the real app and
  runs `screencapture -x` on it (`.github/workflows/ci.yml`, "macOS cold-start capture").
- **The job I propose (not added).** After the cold-start step, or as its own job on `macos-latest`: build
  the probe as `examples/t4_probe.rs`, with `T4_PROBE_THEME=some|none` choosing whether the program returns a
  `Theme` or `None`; for each: `defaults delete -g AppleInterfaceStyle` (light), start the probe, wait for its
  first `system::theme()` line, `defaults write -g AppleInterfaceStyle Dark` (the order allows this on a
  disposable runner), wait up to 10 s for a `theme_changes() Dark` line, upload the probe's log. **The pair of
  runs is the experiment:** if `some` shows no event and `none` shows one, the section above is confirmed.
  **I do not know that `defaults write` alone makes a running app's `effectiveAppearance` change** (I believe
  a notification is needed; a known route is `osascript -e 'tell application "System Events" to tell
  appearance preferences to set dark mode to true'`, which can need an automation permission a runner may
  refuse); the job should try the second when the first shows nothing, and say which worked. It would be
  advisory first, like `macos-measurement` was.

## What was not measured

- A **release** build: all startup times are from a debug build, in a nested niri, on this machine, with
  other projects' work running at times (the series' peak was 89.2 C).
- The **presented frame** after a change (question 4): only up to the `view` call.
- Other portal implementations (GNOME's, KDE's), a Flatpak sandbox, **X11** (the backend flag was Wayland
  only), a **portal restart** (whether the match rule survives it), and how long a hung portal's `Read` takes
  to fail on its own (zbus's default timeout is 25 s by reading; none was observed in 8 s).
- **macOS and Windows:** reading only for macOS, nothing for Windows.
- The effect of `iced`'s `ICED_THEME` environment variable on a `None` theme.
- Whether the **250 ms vs 100 ms split** of the slow-portal cost is what I say it is (question 2).

## Recommendation for T4 (mine, separate from the findings)

1. **`base = "system"` with `None`.** Treat `None` as **"the system has not said"**, which covers no portal,
   no namespace, no preference **and a portal that has not answered yet**, because `iced` cannot tell them
   apart. In force: **Dark** (the RFC's wording stands), with the board saying so: *"Following the system's
   setting is not available here; Dark is in force."* I would consider softening *"not available"* to what is
   true in all four cases (for example *"the system's setting is not known here"*): the 1.5 s portal makes
   the RFC's sentence untrue for a moment. Your call; it is a string.
2. **Start up in two steps, so the first frame is not wrong.** Build the first `view` **neutral** (the
   background only, no text) **until the `system::theme()` reply arrives (55 ms, max 66 in these runs)**, then
   apply it: `Dark` or `Light`, or `None` meaning the fallback. Without this a light-system user would see
   a dark flash of about three frames at every start. Use **the task's reply as the answer and ignore
   `theme_changes()` until it has come**: in every run the reply came after the `None`/mode pair and equalled
   the final state, so the transient `None` can never reach the board. This applies only when `base =
   "system"`; the other three bases know their theme from the first frame.
3. **A slow portal is followed, not waited for.** `iced` already waits at most 200 ms and nothing here can
   make it wait longer without a new dependency (`mundy` is in the lock, but a direct use of it, or of `zbus`,
   would go through the gate). A late answer arrives as one `theme_changes()` event and is applied like any
   change (point 4). **The user would see the switch for a portal slower than about 200 ms; that is rare**
   (this desktop's answers in 0.4 ms) **and it is not made worse by T4:** the 350 ms startup cost is today's.
4. **A change while running** is one message; apply it by the same code that applies the picker's choice
   after `Ctrl+Alt+C`'s reload: compute the settings for the mode's built-in theme with the user's `[theme]`
   colors over it through the guard (T3's `ConfigStore::preview_theme` is that computation) and put the
   result in force, **without writing the file**. Measured cost to an `update`: 0.4 to 4.8 ms. A change **to
   `None`** (the portal says "no preference" after being Dark or Light) goes to the fallback with the same
   board line; it does not keep the old mode, so what is in force always matches what the board says.
5. **macOS needs the experiment before the design.** By reading, with Tekstide's always-`Some(Theme)` the
   system's change is invisible there. Order the proposed job first; if it confirms the reading, T4's macOS
   half is "return `None` from the theme function when `base = "system"`", and the rest is as above. **If T4
   ships before that is known, `base = "system"` on macOS must say it is not available (that is the RFC's
   own clause for a platform that cannot tell) and not follow a setting it will never receive.** On macOS,
   `None` never arises at startup, so "not available" would have to come from a platform check and not from
   the mode.
6. **No new dependency in any of this,** as the RFC decided; nothing in this spike changes that.

## What went wrong on the way, so the numbers are read with it

- The probe's first build waited **7,954.9 s** for the machine and then **failed to compile** (a closure
  `iced` could not infer); fixed with `fn` items as Tekstide itself uses, rebuilt (4.5 s). The failed log is
  `logs/build-probe-1-failed.log`.
- A first startup series ran **0.3 s after a 1,265.4 s wait and did nothing:** I had stopped one of my own
  background tasks with `TaskStop`, and the nested niri had been started inside it, so it died with it. The
  series now checks the niri before it runs; that run is kept in `logs/aborted-series-1/`.
- **The heat guard wrapped each series, not each probe run.** The guard waits for any other `cargo` on the
  machine for hours; about 40 probe runs each waiting would not have finished. Each case's own start, end and
  duration is in the series logs. The guard also warned that these runs were at niceness **-4, not 19**: a
  `bash` is re-niced by the system's `ananicy-cpp` (the guard's own header says so), so the probe's timings
  are of a normal-priority process.
- One run crossed 85 C (peak 89.2 C, start 61.8 C) and the guard, by design, does not pause: the series are
  timing-bound.
- The untracked `crates/tekstide/examples/t4_probe.rs` stood in the shared working tree **while the guard
  waited** (twice, for the two builds), and was deleted the moment each build ended.

## Runs through the heat guard

| Run | duration (waited) | peak Tctl |
|---|---|---|
| probe build, failed to compile | 0.8 s (7,954.9 s) | 67.2 C |
| probe build, rebuilt | 4.5 s (0.0 s) | 63.1 C |
| smoke case (`logs/smoke/`) | 7.1 s (15.2 s) | 81.8 C |
| aborted series (the niri was gone) | 0.3 s (1,265.4 s) | 66.6 C |
| **startup series**: a to j, 28 probe runs | 213.1 s (2,988.0 s) | 89.2 C, crossed 85 |
| **second series**: change (6 runs), real bus (2), screenshots (3), question 6 (1) | 136.6 s (166.3 s) | 89.2 C, crossed 85 |

## Evidence

`.git-exclude/release-evidence/t4-764/`: `src/` (probe, fake portal, bus config, the two analysis scripts),
`logs/` (every case's `*.probe.log`, `*.fake.log`, `*.monitor.log`, `*.case.txt`; `series-*.log`;
`q5-real-busctl.txt`, `q6.*`, `probe-sha256.txt`), `shots/`. The scripts that drove them are
`.git-exclude/tmp/review-756/t764-*.sh`.

## 2026-12-26: macOS measured (review 766)

**Report only; the macOS design is the reviewer's.** The probe is `crates/tekstide/examples/t4_probe.rs` (`T4_PROBE_THEME=some|none`), driven by `rfcs/handoffs/t4-macos-probe.sh` in the advisory CI job `macos-theme-probe` (`continue-on-error: true`, on `macos-latest`: macOS 26.7.3, build 25G342, `iced` 0.14 over `winit` 0.30). For each variant the job starts light, reads the startup mode, switches to dark by `defaults write -g AppleInterfaceStyle Dark`, waits up to 10 s for a `theme_changes()` line, and if there is none puts the appearance back to light and tries `osascript` (`set dark mode to true`), waiting up to 10 s again. Each run's logs are the job log and the artifact `macos-t4-probe` (kept 14 days).

**Result: the reading of Question 7 is confirmed.**

| variant (the theme function returns) | startup `system::theme()` | `defaults write` | `osascript` |
|---|---|---|---|
| `some` (`Some(Theme)`, as Tekstide does) | `Light` | no `theme_changes()` line in 10 s | **no line in 10 s** |
| `none` (`None`) | `Light` | no line in 10 s | **`theme_changes() Dark`, 230 ms after the call** |

**Three runs, the same result in the last two** (the first has a defect of the driver, below):

| run | sha | `ci` run / job | `some` | `none` |
|---|---|---|---|---|
| 1 | `dc410cf4` | 51875142010 / 160381226474 | Light; neither method showed a line | **started Dark** (see below), so its "no line" says nothing |
| 2 | `88a0d651` | 51877437220 / 160388613344 | Light; neither | Light; `defaults`: no; **`osascript`: Dark after 386 ms** |
| 3 | `8be89924` | 51879493696 / 160395279472 | Light; neither | Light; `defaults`: no; **`osascript`: Dark after 230 ms** |

**Which method worked: `osascript`, and only for `none`.** `defaults write -g AppleInterfaceStyle Dark` changed what `defaults read` says (`Dark`) but **not the live mode** (`osascript`'s `get dark mode` still said `false` right after it), and neither variant saw a change from it. `osascript` was not refused or blocked on the runner (exit 0, no permission prompt, no timeout), and it changed the live mode (`get dark mode` said `true`).

**What the raw logs of run 3 show** (`probe-some.log`, `probe-none.log`, printed in the job's log):
- **At startup, on macOS, `theme_changes()` fires once before the `system::theme()` reply, with `Light`, in both variants** (`some`: 3408 ms, reply 3549 ms; `none`: 352 ms, reply 629 ms). The first view is built with `None` before either. (On Linux the same two lines are `None`, then `Light`, and they come together, then the reply.)
- **`system::theme()` says `Light` in `some` too**, though the program returned `Theme::Dark` and `iced` forces the window's appearance to the program's: the startup read is not the forced one.
- **`some` after the switch:** nothing, for the 10 s of each method, while the live mode was `true` (the second method) and for the rest of the variant. **`none` after the switch:** `theme_changes() Dark` and a view for `Dark`.

**The defect in run 1, fixed in `88a0d651`:** after the `some` variant, the driver put the appearance back to light by deleting the stored value, which does not change the live one, so `none` **started Dark** (`system::theme() Dark`) and the switch to dark was no change. The driver now sets the live mode with `osascript` as well and reports both the stored and the live mode at every step. Runs 2 and 3 start both variants with `stored=unset(light) live_dark=false`.

**Not measured:** a run on another macOS version (the runner image is whatever `macos-latest` is on the day), the **presented frame** after a change (only the `theme_changes()` line and the probe's own `view`), the switch from dark to light, a **manual** switch through System Settings (the job switches by `osascript`, which goes through System Events), a window that exists while the appearance is changed by "Auto" at sunset, and **timing** beyond the two figures above (230 ms and 386 ms from the call to the line, on a loaded runner).

**On Linux** the same probe, run in a nested niri with the fake portal (light, then dark after 3 s), shows `theme_changes() Dark` after the change in **both** variants, as expected (nothing there forces the window's appearance): `.git-exclude/release-evidence/t4-767/logs/smoke-some.probe.log`, `smoke-none.probe.log`. A value other than `some` or `none` exits with code 2 (`smoke-bogus.log`).

## 2026-12-26: macOS, the program's own theme type (review 769)

**Report only.** The probe's third variant, `own` (`crates/tekstide/examples/t4_probe.rs`, `T4_PROBE_THEME=own`): the program's theme is its own type, `OwnTheme`, in place of `iced::Theme`. Its `theme::Base::mode()` returns `Mode::None`; the theme function returns `Some(OwnTheme)`; it has the `Catalog` traits of the two widgets the probe draws, `container` and `text`. The driver (`rfcs/handoffs/t4-macos-probe.sh`) runs it exactly as it runs `none`.

**Result: `own` hears the change, as `none` does.** On `macos-latest` (macOS 26.7.3), workflow `macos-theme-probe`, run 51919855147, job 160524302219, sha `6afe7464`:

| variant (the program's theme) | startup `system::theme()` | `defaults write` | `osascript` |
|---|---|---|---|
| `some` (`Some(iced::Theme)`) | `Light` | no line in 10 s | no line in 10 s |
| `none` (`None`) | `Light` | no line in 10 s | `theme_changes() Dark`, 313 ms after the call |
| **`own`** (`Some(OwnTheme)`, `mode()` is `Mode::None`) | `Light` | no line in 10 s | **`theme_changes() Dark`, 414 ms after the call** |
| `some-dark` (`some`, started with the live mode dark) | `Dark` | not switched | not switched |

`probe-own.log`, from the job's log: `first-view None`, then `theme_changes() Light` (537 ms, before the reply, as in the other variants), `system::theme() Light` (868 ms), and after the switch **`theme_changes() Dark`** at 27124 ms, with `view-for-mode Dark` 0.15 ms after it: the program redrew for the new mode.

**What this does not show:** a program whose theme *changes from a pinned one to `Mode::None` while running* (the probe's `own` is `Mode::None` from the start); the colors Tekstide would draw; another macOS version. Step 2 of slice E has to measure the first on the real application.

**On Linux** the same variant, in a nested niri with the fake portal (light, then dark after 3 s), shows `theme_changes() Dark` after the change (`.git-exclude/release-evidence/t4-767/logs/smoke769-own.probe.log`).

## 2026-12-27: macOS, a window unpinned after the system changed to its mode (review 769, round 2)

**Report only.** The probe's variants `own-pinned` and `own-unpinned` (`crates/tekstide/examples/t4_probe.rs`, `T4_PROBE_THEME=own-pinned|own-unpinned`; the driver is `rfcs/handoffs/t4-macos-probe.sh`). Both use `OwnTheme`, whose mode is now a field. In `own-pinned` the mode is **dark** from the start (the window is pinned) and becomes `Mode::None` when a file appears; `own-unpinned` is `Mode::None` throughout, the control. The driver starts both with the live mode light, switches the system to dark with `osascript`, waits 3 s, creates the file, and for 13 s after it records every `theme_changes()` line. Ten seconds after the file the probe asks `system::theme()` once more. On `macos-latest` (macOS 26.7.3), workflow `macos-theme-probe`, run 52013061354, job 160819701489, sha `3232be2e`.

**Result: the reading is confirmed.** After the unpin `iced`'s answer is stale, and no event corrects it.

| variant | startup `system::theme()` | `theme_changes()` in the 3 s after the switch to dark | in the 13 s after the unpin | `system::theme()` 10 s after the unpin | live mode at the end (`osascript`) |
|---|---|---|---|---|---|
| **`own-pinned`** (dark, then `None`) | `Light` | **none** | **none** | **`Light`** | dark (`true`) |
| `own-unpinned` (`None` throughout) | `Light` | `Dark` | none | `Dark` | dark (`true`) |

`probe-own-pinned.log`, from the job's log: `first-view None`, `theme_changes() Light` (280 ms, before the reply, as in every variant), `system::theme() Light` (295 ms), `unpin program mode now None` (8236 ms), `system::theme() 10s-after-unpin Light` (18254 ms). **There is no other `theme_changes()` line in the run.** `probe-own-unpinned.log`: the same start, `theme_changes() Dark` at 4661 ms (the change, heard), `unpin` at 8570 ms, `system::theme() 10s-after-unpin Dark`.

**What this does not show:** the real application (the probe's window is not Tekstide's); a window pinned to **light** with the system going light from dark (the other direction, by the same reading); another macOS version.

**On Linux** the same two variants, in a nested niri with the fake portal (light, then dark after 3 s; the file after 7 s), show `theme_changes() Dark` at 3009 ms in **both** and `system::theme() 10s-after-unpin Dark` in both (`mundy` reports every change whatever the window's mode): `.git-exclude/release-evidence/t4-767/logs/smoke769r2-own-pinned.probe.log`, `smoke769r2-own-unpinned.probe.log`.
