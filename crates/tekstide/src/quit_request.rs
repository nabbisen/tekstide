//! RFC-081 D7, decided in review 746: the one quit request a macOS menu item can make.
//!
//! `Cmd+Q` is the Quit item of `winit`'s default menu. D7 gives that item an action of Tekstide's
//! own (`quit_menu`), and that action calls [`request`]. The request goes to the shell through
//! the channel below, which the shell subscribes to **in every mode**, as it does the window's
//! close requests: it is the same question, asked by the same code (`begin_quit_request`).
//!
//! **If the shell cannot take the request, [`request`] says so, and the caller ends the process
//! the way `Cmd+Q` did before D7** (`terminate:`, RFC-080's sweep with no question). A key that
//! silently does nothing is worse than one that does not ask.
//!
//! The channel itself is portable, so that it is tested on every platform. Only macOS has a menu
//! item that calls it.

use std::sync::{Mutex, PoisonError};

use iced::futures::channel::mpsc;

/// The sending half, replaced each time the shell opens the channel. `None` until it does.
pub(crate) static SENDER: Mutex<Option<mpsc::UnboundedSender<()>>> = Mutex::new(None);

/// What [`request`] did.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Delivery {
    /// The shell has the request; it will ask, or quit, as a close request does.
    Delivered,
    /// Nobody is listening: the shell has not started its subscription yet, or has stopped.
    ShellCannotTakeIt,
}

/// Opens the channel and returns its receiving half. Called by the shell's subscription when it
/// starts. A later call replaces the earlier channel.
pub fn open() -> mpsc::UnboundedReceiver<()> {
    let (sender, receiver) = mpsc::unbounded();
    *SENDER.lock().unwrap_or_else(PoisonError::into_inner) = Some(sender);
    receiver
}

/// Hands the shell one quit request. Never blocks, never panics.
///
/// A receiver that has been dropped (the shell is ending) is **not** delivered to: the send fails,
/// and so does this.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn request() -> Delivery {
    let guard = SENDER.lock().unwrap_or_else(PoisonError::into_inner);
    match guard.as_ref() {
        Some(sender) if sender.unbounded_send(()).is_ok() => Delivery::Delivered,
        _ => Delivery::ShellCannotTakeIt,
    }
}
