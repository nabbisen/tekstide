//! RFC-081 D7, review 746 (option T2): the macOS `Cmd+Q` retarget, on the macOS runner.
//!
//! Two modes, one program (`harness = false`: `NSApplication` needs the real main thread, which
//! libtest's worker threads are not):
//!
//! - **no argument: the CI guard.** `winit`'s real default menu is built, `quit_menu::install`
//!   retargets the Quit item, and the item's action is sent. The request must reach the shell's
//!   channel; with nobody listening, the fallback must be taken (through a seam, so this process
//!   is not terminated). **A `winit` upgrade that rebuilds the menu or changes the item turns this
//!   red**, which is the RFC's guard.
//! - **`--diagnostic`: what the runner shows, printed, changing nothing in the product.** E1 the
//!   item's `isEnabled` after `menu.update()` in three window states and three configurations; E2
//!   pressing it, by its action and by a synthesised `Cmd+Q` key event; E3 a quit requested by
//!   another process (`NSRunningApplication.terminate()`) of a real process that has RFC-080's
//!   observer registered. It claims no more than that a normal quit requested by another process
//!   runs the sweep, not that this is what the Dock sends.
//!
//! **What this does not show:** no real `Cmd+Q` key press and no real Dock click can be made on a
//! runner, and logout cannot be. The synthesised key event goes through `NSMenu`'s own
//! `performKeyEquivalent:`, which is where a real key press ends up; it is not a key press.
//!
//! Only macOS has anything to run; elsewhere this is an empty program that says so.

#[cfg(not(target_os = "macos"))]
fn main() {
    println!("quit_menu_runner: macOS only; nothing to run on this platform");
}

#[cfg(target_os = "macos")]
#[allow(dead_code)]
#[path = "../src/quit_request.rs"]
mod quit_request;

#[cfg(target_os = "macos")]
#[allow(dead_code)]
#[path = "../src/quit_menu.rs"]
mod quit_menu;

#[cfg(target_os = "macos")]
#[allow(dead_code)]
#[path = "../src/exit_observer.rs"]
mod exit_observer;

#[cfg(target_os = "macos")]
fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match arguments.first().map(String::as_str) {
        None => macos::guard(),
        Some("--diagnostic") => macos::diagnostic(),
        Some("--child-observer") => macos::child_observer(&arguments[1..]),
        Some("--child-terminate") => macos::child_terminate(),
        Some(other) => macos::fail(&format!("unknown argument {other}")),
    }
}

#[cfg(target_os = "macos")]
mod macos {
    use std::io::{BufRead, BufReader};
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::{Duration, Instant};

    use objc2::rc::Retained;
    use objc2::sel;
    use objc2_app_kit::{
        NSApplication, NSEvent, NSEventModifierFlags, NSEventType, NSMenu, NSMenuItem,
        NSRunningApplication,
    };
    use objc2_foundation::{MainThreadMarker, NSPoint, NSString};
    use winit::application::ApplicationHandler;
    use winit::event::WindowEvent;
    use winit::event_loop::{ActiveEventLoop, EventLoop};
    use winit::platform::pump_events::{EventLoopExtPumpEvents, PumpStatus};
    use winit::window::{Window, WindowAttributes, WindowId};

    use super::{quit_menu, quit_request};

    pub fn fail(message: &str) -> ! {
        eprintln!("quit_menu_runner: FAILED: {message}");
        std::process::exit(1);
    }

    fn main_thread() -> MainThreadMarker {
        MainThreadMarker::new()
            .unwrap_or_else(|| fail("main() is not on the main thread; NSApplication needs it"))
    }

    // ---- driving `winit` ------------------------------------------------------------------

    /// `winit`'s application handler: makes one window when asked, and ignores every event.
    #[derive(Default)]
    struct Pump {
        make_window: bool,
        window: Option<Window>,
    }

    impl ApplicationHandler for Pump {
        fn resumed(&mut self, event_loop: &ActiveEventLoop) {
            if self.make_window && self.window.is_none() {
                let attributes = WindowAttributes::default().with_title("quit_menu_runner");
                match event_loop.create_window(attributes) {
                    Ok(window) => self.window = Some(window),
                    Err(error) => eprintln!("quit_menu_runner: no window could be made: {error}"),
                }
            }
        }

        fn window_event(&mut self, _: &ActiveEventLoop, _: WindowId, _: WindowEvent) {}
    }

    struct Harness {
        event_loop: EventLoop<()>,
        pump: Pump,
    }

    impl Harness {
        /// Builds the real `winit` event loop and pumps it until the application has launched, so
        /// that `winit` has built its default menu (it does that in
        /// `applicationDidFinishLaunching:`).
        fn launch(make_window: bool) -> Self {
            let event_loop = EventLoop::new()
                .unwrap_or_else(|error| fail(&format!("no event loop could be made: {error}")));
            let mut harness = Self {
                event_loop,
                pump: Pump {
                    make_window,
                    window: None,
                },
            };
            harness.pump_for(Duration::from_millis(800));
            harness
        }

        fn pump_for(&mut self, duration: Duration) {
            let started = Instant::now();
            while started.elapsed() < duration {
                if let PumpStatus::Exit(code) = self
                    .event_loop
                    .pump_app_events(Some(Duration::from_millis(20)), &mut self.pump)
                {
                    fail(&format!("the event loop exited with {code}"));
                }
            }
        }
    }

    fn main_menu(mtm: MainThreadMarker) -> Retained<NSMenu> {
        let application = NSApplication::sharedApplication(mtm);
        // SAFETY: a plain getter (Apple, `NSApplication.mainMenu`).
        unsafe { application.mainMenu() }
            .unwrap_or_else(|| fail("winit built no main menu: NSApp.mainMenu is nil"))
    }

    /// The Quit item, wherever `winit` put it, and the menu that holds it.
    fn quit_item_and_menu(
        mtm: MainThreadMarker,
        action: objc2::runtime::Sel,
    ) -> Option<(Retained<NSMenuItem>, Retained<NSMenu>)> {
        let item = quit_menu::find_item_by_action(&main_menu(mtm), action)?;
        // SAFETY: a plain getter (Apple, `NSMenuItem.menu`).
        let menu = unsafe { item.menu() }?;
        Some((item, menu))
    }

    /// Sends the item's action as a menu selection does. Apple: `performActionForItem(at:)`
    /// "Causes the application to send the action message of a specified menu item to its target".
    /// It does **not** validate (`NSMenu.update()` does), so it says nothing about enabled-ness.
    fn press_by_action(menu: &NSMenu, item: &NSMenuItem) {
        // SAFETY: the index comes from the same menu, one line earlier.
        unsafe {
            let index = menu.indexOfItem(item);
            assert!(index >= 0, "the item is in its own menu");
            menu.performActionForItemAtIndex(index);
        }
    }

    /// A `Cmd+Q` key-down event, synthesised, sent through the **main menu's** own
    /// `performKeyEquivalent:`: the path a real key press ends at. Returns whether the menu took it.
    fn press_by_key_equivalent(mtm: MainThreadMarker) -> Option<bool> {
        let characters = NSString::from_str("q");
        // SAFETY: arguments as Apple documents `keyEventWithType:...`: a key-down, no window, no
        // context, characters "q", the `Q` key code (12).
        let event = unsafe {
            NSEvent::keyEventWithType_location_modifierFlags_timestamp_windowNumber_context_characters_charactersIgnoringModifiers_isARepeat_keyCode(
                NSEventType::KeyDown,
                NSPoint::new(0.0, 0.0),
                NSEventModifierFlags::NSEventModifierFlagCommand,
                0.0,
                0,
                None,
                &characters,
                &characters,
                false,
                12,
            )
        }?;
        let menu = main_menu(mtm);
        // SAFETY: a documented method on a live menu, with a live event.
        Some(unsafe { menu.performKeyEquivalent(&event) })
    }

    // ---- the CI guard ---------------------------------------------------------------------

    static FALLBACK_TAKEN: AtomicBool = AtomicBool::new(false);

    fn recording_fallback(_mtm: MainThreadMarker) {
        FALLBACK_TAKEN.store(true, Ordering::SeqCst);
    }

    /// RFC-081 D7's guard: the Quit item's action produces a quit request, and the fallback
    /// produces `terminate:` (here, through the seam, so that this process survives).
    pub fn guard() {
        let mtm = main_thread();
        let _harness = Harness::launch(false);

        // `winit`'s menu is what the RFC says it is: an item with the action `terminate:`.
        let before = quit_item_and_menu(mtm, sel!(terminate:)).unwrap_or_else(|| {
            fail("winit's default menu has no item with the action terminate: (a winit upgrade?)")
        });
        // SAFETY: a plain getter on a live item (Apple, `NSMenuItem.keyEquivalent`: "The menu
        // item's unmodified key equivalent").
        let key = unsafe { before.0.keyEquivalent() }.to_string();
        if key != "q" {
            fail(&format!(
                "winit's Quit item has the key equivalent {key:?}, not \"q\""
            ));
        }

        match quit_menu::install(mtm, recording_fallback) {
            Ok(quit_menu::Installed::Retargeted) => {}
            other => fail(&format!("install did not retarget the item: {other:?}")),
        }
        // Retargeted: the action is ours now, and nothing else is left with `terminate:`.
        if quit_item_and_menu(mtm, sel!(terminate:)).is_some() {
            fail("an item with the action terminate: is still in the menu after install");
        }
        let (item, menu) = quit_item_and_menu(mtm, quit_menu::request_quit_selector())
            .unwrap_or_else(|| fail("the retargeted item cannot be found by its new action"));
        // SAFETY: a plain getter.
        if unsafe { item.target() }.is_none() {
            fail("the retargeted item has no target");
        }

        // The action produces a quit request while the shell listens.
        let mut receiver = quit_request::open();
        FALLBACK_TAKEN.store(false, Ordering::SeqCst);
        press_by_action(&menu, &item);
        if receiver.try_recv().is_err() {
            fail("pressing the Quit item produced no quit request");
        }
        if FALLBACK_TAKEN.load(Ordering::SeqCst) {
            fail("pressing the Quit item took the fallback although the shell was listening");
        }

        // With nobody listening, the fallback is taken, and no request is made.
        drop(receiver);
        press_by_action(&menu, &item);
        if !FALLBACK_TAKEN.load(Ordering::SeqCst) {
            fail("pressing the Quit item with nobody listening did nothing: Cmd+Q would be dead");
        }

        println!("quit_menu_runner: ok");
    }

    // ---- the diagnostic -------------------------------------------------------------------

    fn describe_windows(mtm: MainThreadMarker) -> String {
        let application = NSApplication::sharedApplication(mtm);
        // SAFETY: plain getters on the shared application and its windows.
        unsafe {
            let windows = application.windows();
            let first = windows.iter().next();
            format!(
                "windows={} keyWindow={} mainWindow={} miniaturized={} visible={} active={}",
                windows.len(),
                application.keyWindow().is_some(),
                application.mainWindow().is_some(),
                first.map(|w| w.isMiniaturized()).unwrap_or(false),
                first.map(|w| w.isVisible()).unwrap_or(false),
                application.isActive(),
            )
        }
    }

    /// `isEnabled` after `NSMenu.update()` for the item as currently configured.
    fn enabled_after_update(menu: &NSMenu, item: &NSMenuItem) -> bool {
        // SAFETY: `update` and `isEnabled` are documented methods on a live menu and item.
        unsafe {
            menu.update();
            item.isEnabled()
        }
    }

    /// The item as `winit` built it: `terminate:`, no target.
    fn restore_original(item: &NSMenuItem) {
        // SAFETY: `action` and `target` are settable (Apple).
        unsafe {
            item.setAction(Some(sel!(terminate:)));
            item.setTarget(None);
        }
    }

    /// E1 for one window state: the three configurations of the one Quit item.
    fn e1(mtm: MainThreadMarker, state: &str) {
        // The item is `terminate:` here, either as `winit` built it or restored.
        let Some((item, menu)) = quit_item_and_menu(mtm, sel!(terminate:)) else {
            println!("E1 state={state} NO ITEM with the action terminate:");
            return;
        };
        // SAFETY: plain getter.
        let autoenables = unsafe { menu.autoenablesItems() };
        let baseline = enabled_after_update(&menu, &item);

        // SAFETY: `action` and `target` are settable (Apple).
        unsafe {
            item.setAction(Some(sel!(performClose:)));
            item.setTarget(None);
        }
        let perform_close_nil_target = enabled_after_update(&menu, &item);
        restore_original(&item);

        let t2 = match quit_menu::install(mtm, recording_fallback) {
            Ok(_) => quit_item_and_menu(mtm, quit_menu::request_quit_selector())
                .map(|(item, menu)| enabled_after_update(&menu, &item)),
            Err(error) => {
                println!("E1 state={state} install failed: {error:?}");
                None
            }
        };
        println!(
            "E1 state={state} [{}] autoenablesItems={autoenables} \
             terminate:/nil={baseline} performClose:/nil={perform_close_nil_target} T2={t2:?}",
            describe_windows(mtm)
        );
    }

    /// E2 for one window state, with T2 installed: both ways of pressing, with a listener, and
    /// what the main menu says to a synthesised `Cmd+Q`.
    fn e2(mtm: MainThreadMarker, state: &str) {
        let Some((item, menu)) = quit_item_and_menu(mtm, quit_menu::request_quit_selector()) else {
            println!("E2 state={state} the retargeted item is not in the menu");
            return;
        };
        let mut receiver = quit_request::open();
        FALLBACK_TAKEN.store(false, Ordering::SeqCst);

        press_by_action(&menu, &item);
        let by_action = receiver.try_recv().is_ok();

        enabled_after_update(&menu, &item);
        let key = press_by_key_equivalent(mtm);
        let by_key = receiver.try_recv().is_ok();

        println!(
            "E2 state={state} by-action: request={by_action}  by-synthesised-Cmd+Q: menu-took-it={key:?} \
             request={by_key}  fallback-taken={}",
            FALLBACK_TAKEN.load(Ordering::SeqCst)
        );
        // Put the original item back for the next state's E1.
        restore_original(&item);
    }

    pub fn diagnostic() {
        let mtm = main_thread();
        let mut harness = Harness::launch(true);
        println!("DIAG launched: {}", describe_windows(mtm));
        if let Some(window) = harness.pump.window.as_ref() {
            window.focus_window();
        }
        harness.pump_for(Duration::from_millis(1200));

        // State 1: a window, asked to be key.
        println!("DIAG state key-window requested: {}", describe_windows(mtm));
        e1(mtm, "key-window");
        e2_after_install(mtm, "key-window");

        // State 2: the window minimised.
        if let Some(window) = harness.pump.window.as_ref() {
            window.set_minimized(true);
        }
        harness.pump_for(Duration::from_millis(2500));
        e1(mtm, "minimised");
        e2_after_install(mtm, "minimised");

        // State 3: no window.
        harness.pump.window = None;
        harness.pump_for(Duration::from_millis(1500));
        e1(mtm, "no-window");
        e2_after_install(mtm, "no-window");

        // E2d: with nobody listening the fallback is taken. A listener was dropped by `e2`, and
        // `e2` put the original item back, so retarget it again first.
        let _ = quit_menu::install(mtm, recording_fallback);
        FALLBACK_TAKEN.store(false, Ordering::SeqCst);
        if let Some((item, menu)) = quit_item_and_menu(mtm, quit_menu::request_quit_selector()) {
            press_by_action(&menu, &item);
        }
        println!(
            "E2d nobody listening: fallback-taken={}",
            FALLBACK_TAKEN.load(Ordering::SeqCst)
        );

        // E2e: the product's own fallback, `terminate:`, in a child: does it post the
        // notification, and does the observer run?
        e2e_real_terminate();

        // E3: a quit requested by another process, of a real process with RFC-080's observer.
        for method in ["running-application", "system-events"] {
            e3(method);
        }
        println!("quit_menu_runner: diagnostic done");
    }

    /// Installs T2 (idempotent) and runs E2 for the state.
    fn e2_after_install(mtm: MainThreadMarker, state: &str) {
        let _ = quit_menu::install(mtm, recording_fallback);
        e2(mtm, state);
        // `e2` restored the original item; the next `e1` will install again.
    }

    // ---- E2e: the real `terminate:` fallback, in a child ------------------------------------

    /// The child: observes `willTerminate`, installs the **product's** fallback, presses with nobody
    /// listening, and so calls the real `-[NSApplication terminate:]`.
    pub fn child_terminate() {
        let mtm = main_thread();
        use block2::RcBlock;
        use objc2_app_kit::NSApplicationWillTerminateNotification;
        use objc2_foundation::{NSNotification, NSNotificationCenter};
        use std::ptr::NonNull;

        let block = RcBlock::new(|_n: NonNull<NSNotification>| {
            println!("CHILD willTerminateNotification observed");
        });
        // SAFETY: AppKit's own static name, no object, no queue, a `'static` block that only prints.
        let _observer = unsafe {
            NSNotificationCenter::defaultCenter().addObserverForName_object_queue_usingBlock(
                Some(NSApplicationWillTerminateNotification),
                None,
                None,
                &block,
            )
        };
        let mut harness = Harness::launch(false);
        quit_menu::install(mtm, quit_menu::terminate).unwrap_or_else(|e| fail(&format!("{e:?}")));
        let (item, menu) = quit_item_and_menu(mtm, quit_menu::request_quit_selector())
            .unwrap_or_else(|| fail("no retargeted item"));
        println!("CHILD pressing with nobody listening");
        press_by_action(&menu, &item);
        // Reached only if `terminate:` returned.
        println!("CHILD terminate: returned");
        harness.pump_for(Duration::from_millis(500));
        println!("CHILD still alive after 500 ms");
    }

    fn e2e_real_terminate() {
        let output = Command::new(std::env::current_exe().expect("own path"))
            .arg("--child-terminate")
            .output();
        match output {
            Ok(output) => {
                println!("E2e child exit status: {}", output.status);
                for line in String::from_utf8_lossy(&output.stdout).lines() {
                    println!("E2e {line}");
                }
                for line in String::from_utf8_lossy(&output.stderr).lines().take(8) {
                    println!("E2e stderr {line}");
                }
            }
            Err(error) => println!("E2e could not start the child: {error}"),
        }
    }

    // ---- E3: a quit requested by another process --------------------------------------------

    /// Used by the child only.
    fn ps_state(pid: u32) -> Option<String> {
        let output = Command::new("/bin/ps")
            .args(["-o", "stat=", "-p", &pid.to_string()])
            .stderr(Stdio::null())
            .output()
            .ok()?;
        let text = String::from_utf8_lossy(&output.stdout).trim().to_owned();
        (!text.is_empty()).then_some(text)
    }

    fn job_is_alive(pid: u32) -> bool {
        ps_state(pid).is_some_and(|state| !state.starts_with('Z') && !state.contains('E'))
    }

    struct Project {
        id: tekstide_core::domain::ProjectId,
        root: PathBuf,
    }

    impl tekstide_core::runtime::terminal::TerminalLaunchProject for Project {
        fn id(&self) -> &tekstide_core::domain::ProjectId {
            &self.id
        }
        fn canonical_root_path(&self) -> &Path {
            &self.root
        }
    }

    /// The child for E3: RFC-080's observer registered, a live session with a job that ignores
    /// `HUP`, then the event loop pumped until the quit event ends the process.
    pub fn child_observer(arguments: &[String]) {
        use tekstide_core::runtime::terminal::{
            TerminalLaunchSpec, TerminalRuntime, TerminalRuntimeHandle,
        };
        let root = PathBuf::from(
            arguments
                .first()
                .unwrap_or_else(|| fail("--child-observer needs a directory")),
        );
        let _mtm = main_thread();
        super::exit_observer::observe_will_terminate();
        let mut harness = Harness::launch(false);

        let project = Project {
            id: tekstide_core::domain::ProjectId::new_uuid(),
            root: root.clone(),
        };
        let spec = TerminalLaunchSpec::plain_shell(project.id.clone(), "Shell", &root, "/bin/sh");
        let mut runtime = TerminalRuntime::new();
        let (terminal, _) = runtime
            .launch_project_shell(&project, spec)
            .unwrap_or_else(|e| fail(&format!("launch: {e:?}")));
        let handle = TerminalRuntimeHandle::new(terminal.id.clone(), project.id.clone());
        let pid_file = root.join("job");
        let command = format!(
            "sh -c 'trap \"\" HUP; echo $$ > \"$0\"; exec sleep 300' '{}' &\n",
            pid_file.display()
        );
        runtime
            .write_input(&handle, command.as_bytes())
            .unwrap_or_else(|e| fail(&format!("write_input: {e:?}")));
        let started = Instant::now();
        let job: u32 = loop {
            if let Ok(text) = std::fs::read_to_string(&pid_file)
                && text.ends_with('\n')
                && let Ok(pid) = text.trim().parse()
            {
                break pid;
            }
            if started.elapsed() > Duration::from_secs(20) {
                fail("the job never wrote its pid");
            }
            std::thread::sleep(Duration::from_millis(10));
        };
        println!("JOB {job}");
        println!("READY {}", std::process::id());
        use std::io::Write;
        let _ = std::io::stdout().flush();

        // Pump until the quit event ends the process; give up after 40 s.
        harness.pump_for(Duration::from_secs(40));
        println!("CHILD no quit arrived within 40 s");
    }

    fn e3(method: &str) {
        let root = std::env::temp_dir().join(format!(
            "tekstide-quit-menu-e3-{}-{method}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        if std::fs::create_dir_all(&root).is_err() {
            println!("E3 method={method} could not make a temp dir");
            return;
        }
        let root = std::fs::canonicalize(&root).unwrap_or(root);
        let Ok(mut child) = Command::new(std::env::current_exe().expect("own path"))
            .args(["--child-observer"])
            .arg(&root)
            .stdout(Stdio::piped())
            .spawn()
        else {
            println!("E3 method={method} could not start the child");
            return;
        };
        let stdout = child.stdout.take().expect("piped");
        let mut lines = BufReader::new(stdout).lines();
        let (mut job, mut pid) = (None, None);
        for line in lines.by_ref().map_while(Result::ok) {
            println!("E3 child: {line}");
            if let Some(value) = line.strip_prefix("JOB ") {
                job = value.trim().parse::<u32>().ok();
            }
            if let Some(value) = line.strip_prefix("READY ") {
                pid = value.trim().parse::<i32>().ok();
                break;
            }
        }
        let (Some(job), Some(pid)) = (job, pid) else {
            println!("E3 method={method} the child never became ready");
            let _ = child.kill();
            return;
        };

        let sent = match method {
            "running-application" => {
                // Give LaunchServices a moment to know the child as an application.
                let mut sent = None;
                for _ in 0..50 {
                    // SAFETY: documented class method and instance method (Apple,
                    // `NSRunningApplication`); `terminate` only sends the request.
                    let application = unsafe {
                        NSRunningApplication::runningApplicationWithProcessIdentifier(pid)
                    };
                    if let Some(application) = application {
                        sent = Some(unsafe { application.terminate() });
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
                format!("{sent:?}")
            }
            _ => {
                let script = format!(
                    "tell application \"System Events\" to tell (first process whose unix id is {pid}) to quit"
                );
                match Command::new("/usr/bin/osascript")
                    .args(["-e", &script])
                    .output()
                {
                    Ok(output) => format!(
                        "osascript status={} stderr={}",
                        output.status,
                        String::from_utf8_lossy(&output.stderr).trim()
                    ),
                    Err(error) => format!("osascript could not run: {error}"),
                }
            }
        };

        // Did the child end, and was the job swept?
        let deadline = Instant::now() + Duration::from_secs(20);
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break Some(status.to_string()),
                Ok(None) if Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(100))
                }
                _ => break None,
            }
        };
        for line in lines.map_while(Result::ok) {
            println!("E3 child: {line}");
        }
        std::thread::sleep(Duration::from_millis(500));
        let swept = !job_is_alive(job);
        println!("E3 method={method} sent={sent} child-ended={status:?} job-swept={swept}");
        if job_is_alive(job) {
            let _ = Command::new("/bin/kill")
                .args(["-9", &job.to_string()])
                .status();
        }
        let _ = child.kill();
        let _ = std::fs::remove_dir_all(&root);
    }
}
