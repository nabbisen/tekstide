//! RFC-080, decided in review 735: macOS's `Cmd+Q` runs the exit sweep.
//!
//! `Cmd+Q` is the Quit item of winit's default menu, which sends `-[NSApplication terminate:]`.
//! Apple documents that, when `applicationShouldTerminate:` allows it, `terminate:` posts
//! `NSApplicationWillTerminateNotification` to the default notification center. Apple does **not**
//! document how the process ends after that, so `atexit` is not relied on for this route. This
//! module observes the notification instead, which touches nothing of winit's own delegate.
//!
//! Two conditions make the notification arrive, both checked in the pinned sources (winit 0.30.13,
//! iced_winit 0.14.0): nothing implements `applicationShouldTerminate:`, so the default
//! (`terminateNow`) applies; and nothing enables sudden termination, which Apple says suppresses
//! the notification. If either changes, the claim has to be rechecked.
//!
//! This file is also compiled into the `will_terminate_observer` test (`#[path]`), which needs the
//! real main thread that a libtest worker thread is not.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::ptr::NonNull;

use block2::RcBlock;
use objc2_app_kit::NSApplicationWillTerminateNotification;
use objc2_foundation::{NSNotification, NSNotificationCenter};

/// Registers, once, an observer of `NSApplicationWillTerminateNotification` on the default
/// notification center that runs [`tekstide_core::runtime::terminal::sweep_all_live_sessions_for_exit`].
///
/// The block runs on the thread that posts the notification, which for `terminate:` is the main
/// thread, and the process ends only after it returns. It cannot unwind into Objective-C: a panic
/// is caught and dropped (the sweep reports on `stderr` by itself).
///
/// The observer is deliberately never removed: the notification center keeps it for the life of
/// the process, which is the point.
pub fn observe_will_terminate() {
    let block = RcBlock::new(|_notification: NonNull<NSNotification>| {
        let _ = catch_unwind(AssertUnwindSafe(|| {
            tekstide_core::runtime::terminal::sweep_all_live_sessions_for_exit();
        }));
    });
    // SAFETY: `defaultCenter` has no preconditions. `NSApplicationWillTerminateNotification` is an
    // extern static `NSString` that AppKit defines for the life of the process. A `None` object and
    // a `None` queue mean "any sender" and "run on the posting thread", both documented. The block
    // is `'static` (it captures nothing), and its only effect is a call that is safe from any
    // thread. The returned observer is leaked on purpose, as the function's doc says.
    unsafe {
        let observer = NSNotificationCenter::defaultCenter()
            .addObserverForName_object_queue_usingBlock(
                Some(NSApplicationWillTerminateNotification),
                None,
                None,
                &block,
            );
        std::mem::forget(observer);
    }
}
