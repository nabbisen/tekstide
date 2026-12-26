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
//! - `T4_PROBE_THEME=none`: it returns `None`;
//! - `T4_PROBE_THEME=own`: the program's theme is **its own type** (`OwnTheme`, in place of `iced::Theme`),
//!   whose `theme::Base::mode()` returns `Mode::None`, and the function returns `Some(OwnTheme)`. It has the
//!   `Catalog` traits of the two widgets the probe draws (`container`, `text`). Review 769 (RFC-083 T4,
//!   slice E, step 1): does an unpinned window of this kind hear the system, as `none` did?
//!
//! - `T4_PROBE_THEME=own-pinned` (review 769, round 2): `OwnTheme` again, but its mode is **pinned dark** at
//!   the start and goes to `Mode::None` when the file named by `T4_PROBE_UNPIN_FILE` appears. It tests what
//!   happens to the system's answer when a window is unpinned after the system changed *to the pinned mode*
//!   while it was pinned (by reading, `winit` sends no event then);
//! - `T4_PROBE_THEME=own-unpinned`: the control for `own-pinned`: the same, with `Mode::None` throughout.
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
//! - `T4_PROBE_THEME` = `some` (the default), `none`, `own`, `own-pinned` or `own-unpinned`; any other value
//!   is refused, exit code 2;
//! - `T4_PROBE_SECS` (default 12): how long to run before exiting;
//! - `T4_PROBE_UNPIN_FILE` (`own-pinned` and `own-unpinned` only): when this file exists the probe stamps
//!   `unpin`, switches an `own-pinned` program's mode to `Mode::None`, and 10 s later asks `system::theme()`
//!   once more (a `system::theme() 10s-after-unpin` line). The driver creates the file 3 s after it
//!   switched the system's appearance.

use iced::widget::{container, text};
use iced::{Color, Element, Length, Subscription, Task, Theme, theme};
use std::cell::Cell;
use std::io::Write;
use std::sync::OnceLock;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

static START: OnceLock<Instant> = OnceLock::new();

/// Which of the three variants this run is (`T4_PROBE_THEME`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Variant {
    /// The theme function returns `Some(iced::Theme)`.
    Some,
    /// It returns `None`.
    None,
    /// The program's theme is `OwnTheme`, whose mode is `Mode::None`; the function returns `Some(OwnTheme)`.
    Own,
    /// `OwnTheme`, pinned dark until the unpin file appears, then `Mode::None`.
    OwnPinned,
    /// `OwnTheme`, `Mode::None` throughout; the control of `OwnPinned`, with the same unpin file and stamps.
    OwnUnpinned,
}

impl Variant {
    fn name(self) -> &'static str {
        match self {
            Self::Some => "some",
            Self::None => "none",
            Self::Own => "own",
            Self::OwnPinned => "own-pinned",
            Self::OwnUnpinned => "own-unpinned",
        }
    }
}

static VARIANT: OnceLock<Variant> = OnceLock::new();

fn variant() -> Variant {
    VARIANT.get().copied().unwrap_or(Variant::Some)
}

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
    /// The answer of the one `system::theme()` asked 10 s after the unpin.
    Later(theme::Mode),
    Tick,
}

struct State {
    shown: theme::Mode,
    seen_first_view: Cell<bool>,
    last_viewed: Cell<Option<theme::Mode>>,
    limit: Duration,
    /// `own-pinned`: the program's mode is `Mode::None` from here on (the unpin file was seen).
    unpinned: bool,
    /// The unpin file was seen at this instant (`own-pinned` and `own-unpinned`).
    triggered: Option<Instant>,
    /// The late `system::theme()` was asked.
    asked_later: bool,
}

fn boot() -> (State, Task<Message>) {
    stamp("boot", &format!("T4_PROBE_THEME={}", variant().name()));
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
            unpinned: false,
            triggered: None,
            asked_later: false,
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
        Message::Later(mode) => {
            stamp("system::theme()", &format!("10s-after-unpin {mode:?}"));
            Task::none()
        }
        Message::Tick => {
            if START.get().is_some_and(|s| s.elapsed() >= state.limit) {
                stamp("exit", "");
                return iced::exit();
            }
            if state.triggered.is_none()
                && matches!(variant(), Variant::OwnPinned | Variant::OwnUnpinned)
                && unpin_file().is_some_and(|path| path.exists())
            {
                state.triggered = Some(Instant::now());
                state.unpinned = true;
                stamp(
                    "unpin",
                    &format!("program mode now {:?}", program_mode(state)),
                );
            }
            if let Some(at) = state.triggered
                && !state.asked_later
                && at.elapsed() >= Duration::from_secs(10)
            {
                state.asked_later = true;
                return iced::system::theme().map(Message::Later);
            }
            Task::none()
        }
    }
}

/// What both views share: the probe's two stamps, and the colors for the last mode told.
fn paint(state: &State) -> (Color, Color) {
    if !state.seen_first_view.get() {
        state.seen_first_view.set(true);
        stamp("first-view", &format!("{:?}", state.shown));
    }
    if state.last_viewed.get() != Some(state.shown) {
        state.last_viewed.set(Some(state.shown));
        stamp("view-for-mode", &format!("{:?}", state.shown));
    }
    match state.shown {
        theme::Mode::None => (Color::from_rgb8(0x80, 0x80, 0x80), Color::BLACK),
        theme::Mode::Light => (Color::WHITE, Color::BLACK),
        theme::Mode::Dark => (Color::BLACK, Color::WHITE),
    }
}

/// The view of `some` and `none`, over `iced::Theme`.
fn view(state: &State) -> Element<'_, Message> {
    let (background, foreground) = paint(state);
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

/// The view of `own`, over `OwnTheme`: the same widgets, with their `Catalog`s from `OwnTheme`.
fn view_own(state: &State) -> Element<'_, Message, OwnTheme> {
    let (background, foreground) = paint(state);
    container(
        text(format!("t4 probe: {:?}", state.shown))
            .size(48)
            .color(foreground),
    )
    .center(Length::Fill)
    .style(move |_theme: &OwnTheme| container::Style {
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

/// As Tekstide does with `some`: a `Theme` is always returned (here the dark one), so the window's own mode
/// is the program's, and the system's reading is only what `system::theme()` says. With `none` no theme is
/// returned, so `iced` gives the window no appearance of its own.
fn app_theme(_state: &State) -> Option<Theme> {
    (variant() == Variant::Some).then_some(Theme::Dark)
}

/// **The `own` variant's theme type** (review 769). It has no palette, no mode: `mode()` is `Mode::None`, so
/// `iced_winit` (`window/state.rs`, `conversion::window_theme`) gives the window no appearance of its own.
/// (Review 769, round 2: the mode is a field, so `own-pinned` can pin the window and then let it go.)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct OwnTheme {
    mode: theme::Mode,
}

impl theme::Base for OwnTheme {
    fn default(_preference: theme::Mode) -> Self {
        Self {
            mode: theme::Mode::None,
        }
    }

    fn mode(&self) -> theme::Mode {
        self.mode
    }

    fn base(&self) -> theme::Style {
        theme::Style {
            background_color: Color::from_rgb8(0x80, 0x80, 0x80),
            text_color: Color::BLACK,
        }
    }

    fn palette(&self) -> Option<theme::Palette> {
        None
    }

    fn name(&self) -> &str {
        "t4-probe-own"
    }
}

impl container::Catalog for OwnTheme {
    type Class<'a> = container::StyleFn<'a, Self>;

    fn default<'a>() -> Self::Class<'a> {
        Box::new(|_theme| container::Style::default())
    }

    fn style(&self, class: &Self::Class<'_>) -> container::Style {
        class(self)
    }
}

impl text::Catalog for OwnTheme {
    type Class<'a> = text::StyleFn<'a, Self>;

    fn default<'a>() -> Self::Class<'a> {
        Box::new(|_theme| text::Style::default())
    }

    fn style(&self, class: &Self::Class<'_>) -> text::Style {
        class(self)
    }
}

/// The file whose appearance is the driver's signal to unpin (`T4_PROBE_UNPIN_FILE`).
fn unpin_file() -> Option<std::path::PathBuf> {
    std::env::var_os("T4_PROBE_UNPIN_FILE").map(std::path::PathBuf::from)
}

/// The mode the program tells `iced` its theme has: `None` for every `own` variant except `own-pinned`
/// before the unpin, which is pinned dark.
fn program_mode(state: &State) -> theme::Mode {
    if variant() == Variant::OwnPinned && !state.unpinned {
        theme::Mode::Dark
    } else {
        theme::Mode::None
    }
}

/// The `own` variants return their own theme, whose mode is `program_mode`.
fn own_theme(state: &State) -> Option<OwnTheme> {
    Some(OwnTheme {
        mode: program_mode(state),
    })
}

fn main() -> iced::Result {
    START.get_or_init(Instant::now);
    let chosen = match std::env::var("T4_PROBE_THEME").as_deref() {
        Err(_) | Ok("some") => Variant::Some,
        Ok("none") => Variant::None,
        Ok("own") => Variant::Own,
        Ok("own-pinned") => Variant::OwnPinned,
        Ok("own-unpinned") => Variant::OwnUnpinned,
        Ok(other) => {
            eprintln!(
                "T4_PROBE_THEME must be `some`, `none`, `own`, `own-pinned` or `own-unpinned`, not `{other}`"
            );
            std::process::exit(2);
        }
    };
    let _ = VARIANT.set(chosen);
    stamp("main", "");
    if matches!(
        chosen,
        Variant::Own | Variant::OwnPinned | Variant::OwnUnpinned
    ) {
        iced::application(boot, update, view_own)
            .subscription(subscription)
            .theme(own_theme)
            .run()
    } else {
        iced::application(boot, update, view)
            .subscription(subscription)
            .theme(app_theme)
            .run()
    }
}
