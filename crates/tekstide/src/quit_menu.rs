//! RFC-081 D7, decided in review 746 (option T2): `Cmd+Q` on macOS asks before it quits.
//!
//! `winit` 0.30.13 builds a default menu once, after launch (`platform_impl/macos/menu.rs`,
//! `initialize`, called only from `app_state.rs`'s `did_finish_launching`). Its Quit item has the
//! action `terminate:` and **no target**. This module finds that item by its action and gives it
//! Tekstide's own target, with one action, `requestQuit:`.
//!
//! **Why a target of our own, and not `performClose:`** (review 746, from Apple's pages and
//! `winit`'s source):
//! - `winit`'s window delegate replies `false` to `windowShouldClose:` and queues a close request
//!   instead. Apple's `performClose:` page says that in that case "the system emits the alert
//!   sound". `Cmd+Q` would ask, and beep, every time.
//! - An item with no target is disabled when nothing in the responder chain implements its
//!   action (Apple's *Enabling Menu Items*), and Apple's `isEnabled` page says a disabled item's
//!   "keyboard equivalent is also disabled". So `Cmd+Q` could do nothing at all, for example with
//!   the window minimised. **A fallback cannot be a property of the item, because a disabled item
//!   never runs.** An item whose set target implements the action is enabled, so this action
//!   always runs, and it chooses.
//!
//! The action hands the shell a quit request (`quit_request`). **When the shell cannot take it, the
//! action calls the fallback,** which in the product is `-[NSApplication terminate:]`: RFC-080's
//! sweep, with no question, as `Cmd+Q` did before D7. The fallback is a parameter so that a test
//! can observe it without ending its own process.
//!
//! The Dock's *Quit* and logout do not go through this item, and this module touches neither.
//!
//! This file is also compiled into the `quit_menu_diagnostic` test (`#[path]`), which needs the
//! real main thread that a libtest worker thread is not.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::OnceLock;

use objc2::mutability;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Sel};
use objc2::{ClassType, DeclaredClass, declare_class, msg_send_id, sel};
use objc2_app_kit::{NSApplication, NSMenu, NSMenuItem};
use objc2_foundation::{MainThreadBound, MainThreadMarker, NSObject, NSObjectProtocol};

use crate::quit_request::{self, Delivery};

/// What the action does when the shell cannot take the request.
pub type Fallback = fn(MainThreadMarker);

/// The product's fallback: `-[NSApplication terminate:]`, which is what `Cmd+Q` was before D7.
pub fn terminate(mtm: MainThreadMarker) {
    let application = NSApplication::sharedApplication(mtm);
    // SAFETY: `terminate:` is documented for this use (Apple, `NSApplication.terminate(_:)`: "This
    // method is typically invoked when the user chooses Quit or Exit from the app's menu"). The
    // sender is optional (`Any?`), so `None` is valid.
    unsafe { application.terminate(None) };
}

declare_class!(
    /// The Quit item's target. One action, `requestQuit:`, and nothing else.
    pub struct QuitTarget;

    // SAFETY (`unsafe impl ClassType`): the rules `declare_class!` states for it, each kept here.
    // `Super` is `NSObject`, a real superclass with no ivar of its own that we could shadow.
    // `MainThreadOnly` is right because the object is created, retargeted onto the item and sent
    // its action on the main thread only (Apple, `NSMenuItem.target`: the target is the object the
    // item sends its action to; AppKit sends menu actions from the main thread's event loop).
    // `NAME` is registered once per process and no other class uses it.
    unsafe impl ClassType for QuitTarget {
        type Super = NSObject;
        type Mutability = mutability::MainThreadOnly;
        const NAME: &'static str = "TekstideQuitTarget";
    }

    impl DeclaredClass for QuitTarget {
        type Ivars = Fallback;
    }

    // SAFETY (`unsafe impl NSObjectProtocol`): the class's superclass is `NSObject`, which
    // conforms to the protocol.
    unsafe impl NSObjectProtocol for QuitTarget {}

    // SAFETY (`unsafe impl QuitTarget`, the method block): `requestQuit:` is declared with one
    // object parameter and no return value, the shape of an action method (Apple,
    // `NSMenuItem.action`: "The menu item's action-method selector"; the archived *Enabling Menu
    // Items* guide: an item whose target implements its action is enabled). AppKit passes the
    // item, or nil, as the sender, which `Option<&AnyObject>` accepts.
    unsafe impl QuitTarget {
        #[method(requestQuit:)]
        fn request_quit(&self, _sender: Option<&AnyObject>) {
            let fallback = *self.ivars();
            let mtm = MainThreadMarker::from(self);
            // A panic must not unwind into AppKit. Nothing here can panic (the channel's lock
            // recovers from poisoning), so this is a guard and not a plan.
            let _ = catch_unwind(AssertUnwindSafe(|| press(fallback, mtm)));
        }
    }
);

impl QuitTarget {
    fn new(mtm: MainThreadMarker, fallback: Fallback) -> Retained<Self> {
        let this = mtm.alloc::<Self>().set_ivars(fallback);
        // SAFETY: `init` on a freshly allocated `NSObject` subclass is the designated
        // initialiser, and `set_ivars` has initialised the instance variables it needs.
        unsafe { msg_send_id![super(this), init] }
    }
}

/// What a press of the Quit item does: ask the shell, or fall back.
pub fn press(fallback: Fallback, mtm: MainThreadMarker) {
    if quit_request::request() == Delivery::ShellCannotTakeIt {
        fallback(mtm);
    }
}

/// What [`install`] did.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Installed {
    /// The `terminate:` item now has our target and action.
    Retargeted,
    /// It already had them; nothing was changed.
    AlreadyRetargeted,
}

/// Why [`install`] changed nothing. `Cmd+Q` then stays what `winit` built: `terminate:`, no
/// question, and that is the safe state.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InstallError {
    /// `NSApp.mainMenu` is `nil`: `winit` has not built its menu, or was told not to.
    NoMainMenu,
    /// Neither an item with the action `terminate:` nor one of ours is in the menu: a `winit`
    /// upgrade changed the item. The CI guard exists to turn that into a red run.
    NoQuitItem,
}

/// Kept for the life of the process: `NSMenuItem.target` is `weak`, so nothing else holds it.
static TARGET: OnceLock<MainThreadBound<Retained<QuitTarget>>> = OnceLock::new();

/// The selector of the action [`install`] gives the item.
pub fn request_quit_selector() -> Sel {
    sel!(requestQuit:)
}

/// Finds the first item, at any depth, whose action is `action`.
pub fn find_item_by_action(menu: &NSMenu, action: Sel) -> Option<Retained<NSMenuItem>> {
    // SAFETY: `itemArray` has no preconditions and returns a snapshot (Apple, `NSMenu.items`).
    let items = unsafe { menu.itemArray() };
    for item in items.iter() {
        // SAFETY: `action` and `submenu` are plain getters on a live item (Apple, `NSMenuItem.action`
        // and `.submenu`).
        if unsafe { item.action() } == Some(action) {
            return Some(item.retain());
        }
        if let Some(submenu) = unsafe { item.submenu() }
            && let Some(found) = find_item_by_action(&submenu, action)
        {
            return Some(found);
        }
    }
    None
}

/// Retargets the Quit item. Call it once, **after launch**, when `winit` has built its menu (it
/// builds it before its first event, in `applicationDidFinishLaunching:`). The item is found by
/// its action `terminate:`, never by its position or title.
///
/// `fallback` is baked into the target the first time; a later call reuses that target.
pub fn install(mtm: MainThreadMarker, fallback: Fallback) -> Result<Installed, InstallError> {
    let application = NSApplication::sharedApplication(mtm);
    // SAFETY: `mainMenu` is a plain getter (Apple, `NSApplication.mainMenu`).
    let menu = unsafe { application.mainMenu() }.ok_or(InstallError::NoMainMenu)?;

    let Some(item) = find_item_by_action(&menu, sel!(terminate:)) else {
        return if find_item_by_action(&menu, request_quit_selector()).is_some() {
            Ok(Installed::AlreadyRetargeted)
        } else {
            Err(InstallError::NoQuitItem)
        };
    };

    let target = TARGET
        .get_or_init(|| MainThreadBound::new(QuitTarget::new(mtm, fallback), mtm))
        .get(mtm);
    let target: &AnyObject = target;
    // SAFETY: Apple declares `action` and `target` settable (`var action: Selector? { get set }`,
    // `weak var target: AnyObject? { get set }`). The target implements `requestQuit:` and is kept
    // alive in `TARGET`, because `target` is weak. An item whose set target implements its action
    // is enabled (Apple, *Enabling Menu Items*), so the key always runs this action.
    unsafe {
        item.setAction(Some(request_quit_selector()));
        item.setTarget(Some(target));
    }
    Ok(Installed::Retargeted)
}
