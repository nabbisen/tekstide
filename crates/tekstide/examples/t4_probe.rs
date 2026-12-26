//! **Verification scaffolding for RFC-083 T4, not part of the product** (review 766, kept after the spike of
//! review 764). It is built only by `cargo build -p tekstide --example t4_probe` and by the advisory CI job
//! `macos-theme-probe`; the `tekstide` binary does not contain it.
//!
//! **What it checks:** whether `iced` 0.14 (over `winit` 0.30) tells a program that the system's light or
//! dark setting changed *while the program's own `Theme` is returned*, as Tekstide returns one. By reading
//! (`rfcs/handoffs/083-t4-spike.md`, Question 7), on macOS a returned `Theme` forces the window's
//! appearance, so `winit` ignores the system's change and `iced::system::theme_changes()` does not fire; a
//! program whose theme function returns `None` leaves the window unforced, so it does. This probe is the
//! pair of runs that tests that reading:
//!
//! - `T4_PROBE_THEME=some`: the theme function returns `Some(Theme)` (what Tekstide does);
//! - `T4_PROBE_THEME=none`: it returns `None`.
//!
//! **Its answer depends on `iced`'s and `winit`'s releases**, so it is kept to be run again when either
//! moves, not only once.
//!
//! It boots the way Tekstide does (`iced::application`), asks `iced::system::theme()` once at boot,
//! subscribes to `iced::system::theme_changes()`, and prints every answer on stdout as a `PROBE` line with
//! two clocks:
//!   - `wall` = microseconds since the Unix epoch (so a change made by another process can be subtracted
//!     from its arrival);
//!   - `+ms`  = milliseconds since this process's `main` began (monotonic, `Instant`).
//!
//! The window is painted from the last mode it was told (none grey, light white, dark black), so a capture
//! shows it.
//!
//! Environment:
//! - `T4_PROBE_THEME` = `some` (the default) or `none`; any other value is refused, exit code 2;
//! - `T4_PROBE_SECS` (default 12): how long to run before exiting.

use iced::widget::{container, text};
use iced::{Color, Element, Length, Subscription, Task, Theme, theme};
use std::cell::Cell;
use std::io::Write;
use std::sync::OnceLock;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

static START: OnceLock<Instant> = OnceLock::new();

/// `true` when the theme function returns `Some(Theme)` (`T4_PROBE_THEME=some`), `false` for `None`.
static RETURNS_A_THEME: OnceLock<bool> = OnceLock::new();

fn wall_us() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_micros())
        .unwrap_or(0)
}

fn stamp(tag: &str, detail: &str) {
    let ms = START
        .get()
        .map_or(0.0, |s| s.elapsed().as_secs_f64() * 1000.0);
    let mut out = std::io::stdout().lock();
    let _ = writeln!(
        out,
        "PROBE wall={} +{:.3}ms {} {}",
        wall_us(),
        ms,
        tag,
        detail
    );
    let _ = out.flush();
}

#[derive(Debug, Clone, Copy)]
enum Message {
    Got(theme::Mode),
    Changed(theme::Mode),
    Tick,
}

struct State {
    shown: theme::Mode,
    seen_first_view: Cell<bool>,
    last_viewed: Cell<Option<theme::Mode>>,
    limit: Duration,
}

fn boot() -> (State, Task<Message>) {
    let variant = if returns_a_theme() { "some" } else { "none" };
    stamp("boot", &format!("T4_PROBE_THEME={variant}"));
    let secs = std::env::var("T4_PROBE_SECS")
        .ok()
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(12);
    (
        State {
            shown: theme::Mode::None,
            seen_first_view: Cell::new(false),
            last_viewed: Cell::new(None),
            limit: Duration::from_secs(secs),
        },
        iced::system::theme().map(Message::Got),
    )
}

fn update(state: &mut State, message: Message) -> Task<Message> {
    match message {
        Message::Got(mode) => {
            stamp("system::theme()", &format!("{mode:?}"));
            state.shown = mode;
            Task::none()
        }
        Message::Changed(mode) => {
            stamp("theme_changes()", &format!("{mode:?}"));
            state.shown = mode;
            Task::none()
        }
        Message::Tick => {
            if START.get().is_some_and(|s| s.elapsed() >= state.limit) {
                stamp("exit", "");
                return iced::exit();
            }
            Task::none()
        }
    }
}

fn view(state: &State) -> Element<'_, Message> {
    if !state.seen_first_view.get() {
        state.seen_first_view.set(true);
        stamp("first-view", &format!("{:?}", state.shown));
    }
    if state.last_viewed.get() != Some(state.shown) {
        state.last_viewed.set(Some(state.shown));
        stamp("view-for-mode", &format!("{:?}", state.shown));
    }
    let (background, foreground) = match state.shown {
        theme::Mode::None => (Color::from_rgb8(0x80, 0x80, 0x80), Color::BLACK),
        theme::Mode::Light => (Color::WHITE, Color::BLACK),
        theme::Mode::Dark => (Color::BLACK, Color::WHITE),
    };
    container(
        text(format!("t4 probe: {:?}", state.shown))
            .size(48)
            .color(foreground),
    )
    .center(Length::Fill)
    .style(move |_theme: &Theme| container::Style {
        background: Some(background.into()),
        ..container::Style::default()
    })
    .into()
}

fn subscription(_state: &State) -> Subscription<Message> {
    Subscription::batch([
        iced::system::theme_changes().map(Message::Changed),
        iced::time::every(Duration::from_millis(100)).map(|_| Message::Tick),
    ])
}

fn returns_a_theme() -> bool {
    RETURNS_A_THEME.get().copied().unwrap_or(true)
}

/// As Tekstide does with `some`: a `Theme` is always returned (here the dark one), so the window's own mode
/// is the program's, and the system's reading is only what `system::theme()` says. With `none` no theme is
/// returned, so `iced` gives the window no appearance of its own.
fn app_theme(_state: &State) -> Option<Theme> {
    returns_a_theme().then_some(Theme::Dark)
}

fn main() -> iced::Result {
    START.get_or_init(Instant::now);
    let returns_a_theme = match std::env::var("T4_PROBE_THEME").as_deref() {
        Err(_) | Ok("some") => true,
        Ok("none") => false,
        Ok(other) => {
            eprintln!("T4_PROBE_THEME must be `some` or `none`, not `{other}`");
            std::process::exit(2);
        }
    };
    let _ = RETURNS_A_THEME.set(returns_a_theme);
    stamp("main", "");
    iced::application(boot, update, view)
        .subscription(subscription)
        .theme(app_theme)
        .run()
}
