use std::os::unix::io::AsRawFd;
use std::process::Command;
use std::time::{Duration, Instant};

use super::*;

fn sh(script: &str) -> Command {
    let mut command = Command::new("/bin/sh");
    command.arg("-c").arg(script);
    prepare(&mut command);
    command
}

const BOUNDS: Bounds = Bounds {
    timeout: Duration::from_secs(10),
    max_bytes: 1024,
    reader_grace: None,
};

#[test]
fn a_run_that_ends_returns_its_status_and_what_it_printed() {
    let output = run(sh("printf hello; exit 3"), BOUNDS, None).unwrap();
    assert_eq!(output.status.code(), Some(3));
    assert_eq!(output.stdout, b"hello");
    assert!(!output.stdout_overflowed);
}

#[test]
fn output_over_the_cap_is_cut_and_says_so() {
    let output = run(
        sh("head -c 5000 /dev/zero | tr '\\0' x"),
        Bounds {
            max_bytes: 1000,
            ..BOUNDS
        },
        None,
    )
    .unwrap();
    assert_eq!(output.stdout.len(), 1000);
    assert!(
        output.stdout_overflowed,
        "5000 bytes were printed, 1000 kept"
    );
}

#[test]
fn exactly_the_cap_is_not_an_overflow() {
    let output = run(
        sh("head -c 1000 /dev/zero | tr '\\0' x"),
        Bounds {
            max_bytes: 1000,
            ..BOUNDS
        },
        None,
    )
    .unwrap();
    assert_eq!(output.stdout.len(), 1000);
    assert!(!output.stdout_overflowed);
}

#[test]
fn a_run_past_its_deadline_is_killed() {
    let started = Instant::now();
    let failure = run(
        // `exec`: the shell *is* the sleep, so the kill ends the process that holds the pipe. (A
        // shell that keeps `sleep` as a child would leave it holding the pipe for 30 s, and this
        // runner, with no grace, rightly waits for the pipe: that is `reader_grace`'s own test.)
        sh("exec sleep 30"),
        Bounds {
            timeout: Duration::from_millis(300),
            ..BOUNDS
        },
        None,
    )
    .unwrap_err();
    assert_eq!(failure, RunFailure::TimedOut);
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "the process was killed at its deadline, not waited for"
    );
}

#[test]
fn a_program_that_is_not_there_is_a_spawn_failure() {
    let mut command = Command::new("/nonexistent/tekstide-no-such-program");
    prepare(&mut command);
    assert_eq!(
        run(command, BOUNDS, None).unwrap_err(),
        RunFailure::SpawnFailed
    );
}

#[test]
fn standard_input_is_null_unless_the_caller_gives_some() {
    // `cat` ends at once on a null input; on an inherited terminal or pipe it would wait.
    let output = run(sh("cat; printf done"), BOUNDS, None).unwrap();
    assert_eq!(output.stdout, b"done");
}

#[test]
fn input_given_by_the_caller_reaches_the_program_and_then_ends() {
    let mut command = sh("cat");
    command.stdin(std::process::Stdio::piped());
    let output = run(command, BOUNDS, Some(b"abc".to_vec())).unwrap();
    assert_eq!(output.stdout, b"abc");
}

#[test]
fn a_descriptor_this_process_holds_does_not_reach_the_program() {
    // A descriptor opened without CLOEXEC, as a bug elsewhere could leave one.
    let file = std::fs::File::open("/dev/null").unwrap();
    let fd = file.as_raw_fd();
    // SAFETY: clearing the close-on-exec flag on a descriptor this test owns.
    unsafe {
        libc::fcntl(fd, libc::F_SETFD, 0);
    }
    let output = run(
        sh(&format!(
            "[ -e /proc/self/fd/{fd} ] && printf open || printf closed"
        )),
        BOUNDS,
        None,
    )
    .unwrap();
    // `/proc/self/fd/N` for the shell's own descriptor table: the shell starts with only 0-2
    // from this process, so a leaked descriptor would show here.
    assert_eq!(output.stdout, b"closed");
    drop(file);
}

#[test]
fn a_program_that_leaves_a_child_holding_the_pipe_does_not_hold_a_caller_with_a_grace() {
    let started = Instant::now();
    let output = run(
        // The background sleep inherits standard output and keeps it open for 4 s.
        sh("printf answer; sleep 4 &"),
        Bounds {
            reader_grace: Some(Duration::from_millis(200)),
            ..BOUNDS
        },
        None,
    )
    .unwrap();
    assert_eq!(output.stdout, b"answer");
    assert!(
        started.elapsed() < Duration::from_secs(3),
        "the run ended with the program, not with the pipe"
    );
}
