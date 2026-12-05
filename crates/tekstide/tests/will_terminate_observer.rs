//! RFC-080, review 735, D7 item 4 route (d): on macOS, `NSApplicationWillTerminateNotification`
//! runs the exit sweep.
//!
//! **What this proves, and what it does not.** The test proves our half: with the observer
//! registered, posting the notification makes the sweep run, and a job that ignores `HUP` is dead.
//! Apple's documentation proves the other half: `-[NSApplication terminate:]` posts that
//! notification (see `src/exit_observer.rs`). **No real `terminate:` and no real `Cmd+Q` is sent
//! here**, because either would end this test's own process, and the observer is what must run
//! before that. The notification is posted with `NSApplication.shared` as its object, as Apple's
//! documentation says `terminate:` does.
//!
//! `harness = false`: `NSApplication.shared` needs the real main thread, and libtest runs every
//! test on a worker thread. This file is its own `main`, which runs the test twice over: with no
//! argument it starts itself as a child, and the child does the work and reports on stdout.
//!
//! Only macOS has anything to test; elsewhere this is an empty program that says so.

#[cfg(not(target_os = "macos"))]
fn main() {
    println!("will_terminate_observer: macOS only; nothing to run on this platform");
}

#[cfg(target_os = "macos")]
#[path = "../src/exit_observer.rs"]
mod exit_observer;

#[cfg(target_os = "macos")]
fn main() {
    match std::env::var(macos::ROOT_VARIABLE) {
        Ok(root) => macos::child(std::path::PathBuf::from(root)),
        Err(_) => macos::parent(),
    }
}

#[cfg(target_os = "macos")]
mod macos {
    use std::io::{BufRead, BufReader};
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    use objc2_app_kit::{NSApplication, NSApplicationWillTerminateNotification};
    use objc2_foundation::{MainThreadMarker, NSNotificationCenter};
    use tekstide_core::domain::ProjectId;
    use tekstide_core::runtime::terminal::{
        TerminalLaunchProject, TerminalLaunchSpec, TerminalRuntime, TerminalRuntimeHandle,
    };

    pub const ROOT_VARIABLE: &str = "TEKSTIDE_RFC080_OBSERVER_ROOT";

    struct Project {
        id: ProjectId,
        root: PathBuf,
    }

    impl TerminalLaunchProject for Project {
        fn id(&self) -> &ProjectId {
            &self.id
        }
        fn canonical_root_path(&self) -> &Path {
            &self.root
        }
    }

    fn job_is_alive(pid: u32) -> bool {
        Command::new("/bin/kill")
            .args(["-0", &pid.to_string()])
            .stderr(Stdio::null())
            .status()
            .map(|status| status.success())
            .unwrap_or(true)
    }

    fn fail(message: &str) -> ! {
        eprintln!("will_terminate_observer: FAILED: {message}");
        std::process::exit(1);
    }

    /// Starts the child, reads what it reports, and judges it.
    pub fn parent() {
        let root = std::env::temp_dir().join(format!(
            "tekstide-will-terminate-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&root).unwrap_or_else(|e| fail(&format!("temp root: {e}")));
        let root = std::fs::canonicalize(&root).unwrap_or(root);

        let outcome = (|| {
            let mut child = Command::new(std::env::current_exe().map_err(|e| e.to_string())?)
                .env(ROOT_VARIABLE, &root)
                .stdout(Stdio::piped())
                .spawn()
                .map_err(|e| format!("starting the child: {e}"))?;
            let stdout = child.stdout.take().ok_or("no stdout")?;
            let (mut job, mut alive_after_post) = (None, None);
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if let Some(pid) = line.strip_prefix("JOB ") {
                    job = pid.trim().parse::<u32>().ok();
                } else if let Some(value) = line.strip_prefix("ALIVE_AFTER_POST ") {
                    alive_after_post = Some(value.trim() == "true");
                }
            }
            let status = child.wait().map_err(|e| e.to_string())?;
            // Whatever the child did, a job it left is not left running.
            if let Some(pid) = job.filter(|pid| job_is_alive(*pid)) {
                let _ = Command::new("/bin/kill")
                    .args(["-9", &pid.to_string()])
                    .status();
            }
            if !status.success() {
                return Err(format!("the child ended with {status}"));
            }
            match alive_after_post {
                Some(false) => Ok(()),
                Some(true) => Err(
                    "the job that ignores HUP was still alive after the notification: the observer did not sweep"
                        .to_owned(),
                ),
                None => Err("the child never reported".to_owned()),
            }
        })();
        let _ = std::fs::remove_dir_all(&root);
        match outcome {
            Ok(()) => println!("will_terminate_observer: ok"),
            Err(message) => fail(&message),
        }
    }

    /// Runs on the real main thread.
    pub fn child(root: PathBuf) {
        let mtm = MainThreadMarker::new()
            .unwrap_or_else(|| fail("main() is not on the main thread; NSApplication needs it"));

        // The line the ablation removes.
        super::exit_observer::observe_will_terminate();

        let project = Project {
            id: ProjectId::new_uuid(),
            root: root.clone(),
        };
        let spec = TerminalLaunchSpec::plain_shell(project.id.clone(), "Shell", &root, "/bin/sh");
        let mut runtime = TerminalRuntime::new();
        let (terminal, _) = runtime
            .launch_project_shell(&project, spec)
            .unwrap_or_else(|e| fail(&format!("launch: {e:?}")));
        let handle = TerminalRuntimeHandle::new(terminal.id.clone(), project.id.clone());

        // A job that ignores `HUP`, so that only the sweep's SIGKILL can end it.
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

        // What Apple documents `terminate:` to do: post the notification, with the application as
        // its object, to the default notification center.
        let application = NSApplication::sharedApplication(mtm);
        // SAFETY: the name is AppKit's own static; the object is the live `NSApplication`.
        unsafe {
            NSNotificationCenter::defaultCenter().postNotificationName_object(
                NSApplicationWillTerminateNotification,
                Some(&application),
            );
        }

        // The sweep ran inside the call above; a killed job may be a zombie for a moment.
        let started = Instant::now();
        let alive = loop {
            if !job_is_alive(job) {
                break false;
            }
            if started.elapsed() > Duration::from_secs(2) {
                break true;
            }
            std::thread::sleep(Duration::from_millis(10));
        };
        println!("ALIVE_AFTER_POST {alive}");
        // `runtime` drops here and ends whatever is left, so a red run leaves no job behind.
    }
}
