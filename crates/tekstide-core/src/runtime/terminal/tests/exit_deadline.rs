//! RFC-081 slice B, round 2, item 1: **a measurement, not a test.** How long the real exit sweep
//! takes over ten sessions, and in how many trials it does not confirm one of them.
//!
//! The window close calls `sweep_all_live_sessions_for_exit_detailed()` once for every pane. Its
//! deadline is `EXIT_HANGUP_GRACE` + `EXIT_SWEEP_DEADLINE`, 1.2 s, and a session it has not
//! confirmed by then is what D5 reports as *"Some processes may still be running"*. This
//! measures that call, with the production constants, and **changes none of them**.
//!
//! It is `#[ignore]`d, and it must be run alone: the call sweeps the process-wide registry, which
//! holds every session of every test running in the same process, and sweeping those would kill
//! their jobs. Run with `--exact --ignored --nocapture`, which starts nothing else; the
//! measurement checks that the registry held exactly its own ten sessions, and stops if it did
//! not, because a number taken over other sessions would be a number about something else.
//!
//! It asserts nothing about time. The only thing it asserts is that what it measured was what it
//! meant to measure.

use super::*;

/// Trials of each kind. `TEKSTIDE_EXIT_MEASURE_TRIALS` overrides it, for a quick local look.
const TRIALS: usize = 100;
const TRIALS_VARIABLE: &str = "TEKSTIDE_EXIT_MEASURE_TRIALS";
const SESSIONS: usize = 10;
/// How long after the sweep returns a job may take to show as gone. It is not part of the
/// measurement: it only separates "the sweep said unconfirmed" from "a job really survived".
const JOB_SETTLE: Duration = Duration::from_secs(3);

/// One trial: ten terminals, the real sweep, and what it found.
struct Trial {
    sweep: Duration,
    sessions: usize,
    unconfirmed: usize,
    registry_unavailable: bool,
    jobs_alive_afterwards: usize,
    /// `ps` state of each job still alive after the settle time, read before it is killed.
    survivors: Vec<String>,
}

fn idle_shell(name: &str) -> (CleanupOnDrop, TerminalRuntime) {
    let root = CleanupOnDrop(test_root(name));
    let project = project_session(ProjectId::for_test(1), &root);
    let spec = TerminalLaunchSpec::plain_shell(project.id().clone(), "Shell", &*root, "/bin/sh");
    let mut runtime = TerminalRuntime::new();
    let (terminal, _) = runtime
        .launch_project_shell(&project, spec)
        .expect("plain shell launch should succeed");
    let handle = TerminalRuntimeHandle::new(terminal.id.clone(), project.id().clone());
    launch::wait_for_shell_ready(&mut runtime, &handle);
    (root, runtime)
}

fn trial(jobs_ignore_hup: bool, number: usize) -> Trial {
    let kind = if jobs_ignore_hup { "hup" } else { "idle" };
    let mut keep_alive = Vec::new();
    let mut jobs = Vec::new();
    for index in 0..SESSIONS {
        let name = format!("exit-measure-{kind}-{number}-{index}");
        if jobs_ignore_hup {
            let (root, runtime, _handle, _session, job) = shell_with_a_hup_immune_job(&name);
            jobs.push(job);
            keep_alive.push((root, runtime));
        } else {
            keep_alive.push(idle_shell(&name));
        }
    }

    let started = Instant::now();
    let detail = exit::sweep_all_live_sessions_for_exit_detailed();
    let sweep = started.elapsed();

    let settle_started = Instant::now();
    let mut jobs_alive_afterwards = jobs.len();
    while settle_started.elapsed() < JOB_SETTLE {
        jobs_alive_afterwards = jobs
            .iter()
            .filter(|job| crate::runtime::terminal::process_is_alive(**job as u32))
            .count();
        if jobs_alive_afterwards == 0 {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    // Anything that survived is described (is it running, or only exiting?) and then killed, so a
    // trial never leaves a job behind.
    let mut survivors = Vec::new();
    for job in &jobs {
        if crate::runtime::terminal::process_is_alive(*job as u32) {
            survivors.push(describe_process(*job));
            // SAFETY: a positive pid that a child of this test reported as its own job.
            unsafe { libc::kill(*job, libc::SIGKILL) };
        }
    }
    drop(keep_alive);

    Trial {
        sweep,
        sessions: detail.report.sessions,
        unconfirmed: detail.report.unconfirmed,
        registry_unavailable: detail.report.registry_unavailable,
        jobs_alive_afterwards,
        survivors,
    }
}

/// What `ps` says about a process: its state letters, parent and command, for the log. `ps` is on
/// both platforms; a failure to run it is itself the answer.
fn describe_process(pid: libc::pid_t) -> String {
    match std::process::Command::new("ps")
        .args(["-o", "pid=,ppid=,stat=,command=", "-p", &pid.to_string()])
        .output()
    {
        Ok(output) => String::from_utf8_lossy(&output.stdout).trim().to_owned(),
        Err(error) => format!("ps could not run: {error}"),
    }
}

fn milliseconds(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1000.0
}

/// The value below which `fraction` of the sorted list lies (nearest rank).
fn percentile(sorted: &[f64], fraction: f64) -> f64 {
    let rank = (fraction * sorted.len() as f64).ceil() as usize;
    sorted[rank.clamp(1, sorted.len()) - 1]
}

fn report(label: &str, trials: &[Trial]) {
    let mut times: Vec<f64> = trials.iter().map(|t| milliseconds(t.sweep)).collect();
    times.sort_by(f64::total_cmp);
    let with_unconfirmed = trials.iter().filter(|t| t.unconfirmed > 0).count();
    let unconfirmed_sessions: usize = trials.iter().map(|t| t.unconfirmed).sum();
    let swept: usize = trials.iter().map(|t| t.sessions).sum();
    let survivors: usize = trials.iter().map(|t| t.jobs_alive_afterwards).sum();
    let over_deadline = times.iter().filter(|ms| **ms > 1200.0).count();
    let listed = times
        .iter()
        .map(|ms| format!("{ms:.0}"))
        .collect::<Vec<_>>()
        .join(" ");
    eprintln!("EXIT-DEADLINE {label}: trials={}", trials.len());
    eprintln!(
        "EXIT-DEADLINE {label}: trials_with_an_unconfirmed_session={with_unconfirmed} \
         unconfirmed_sessions={unconfirmed_sessions} of {swept} swept; \
         jobs_still_alive_{}s_after={survivors}; sweeps_over_1200ms={over_deadline}",
        JOB_SETTLE.as_secs()
    );
    eprintln!(
        "EXIT-DEADLINE {label}: sweep_ms min={:.0} p50={:.0} p90={:.0} p99={:.0} max={:.0}",
        times[0],
        percentile(&times, 0.50),
        percentile(&times, 0.90),
        percentile(&times, 0.99),
        times[times.len() - 1]
    );
    eprintln!("EXIT-DEADLINE {label}: sorted sweep_ms: {listed}");
    // In the order the trials ran, so that a slow stretch (a runner still busy with the step before)
    // shows as a stretch and not as a spread.
    let in_order = trials
        .iter()
        .map(|t| format!("{:.0}/{}", milliseconds(t.sweep), t.unconfirmed))
        .collect::<Vec<_>>()
        .join(" ");
    eprintln!("EXIT-DEADLINE {label}: in trial order, sweep_ms/unconfirmed: {in_order}");
    for (number, t) in trials.iter().enumerate() {
        for survivor in &t.survivors {
            eprintln!(
                "EXIT-DEADLINE {label}: trial {number}: a job was still alive {}s after the \
                 sweep returned (unconfirmed in that trial: {}): ps says: {survivor}",
                JOB_SETTLE.as_secs(),
                t.unconfirmed
            );
        }
    }
}

fn machine() -> String {
    let mut load = [0.0_f64; 3];
    // SAFETY: `load` has room for the three averages asked for.
    let read = unsafe { libc::getloadavg(load.as_mut_ptr(), 3) };
    // SAFETY: reads this process's own scheduling priority; nothing is written.
    let niceness = unsafe { libc::getpriority(libc::PRIO_PROCESS, 0) };
    let cores = std::thread::available_parallelism().map_or(0, |n| n.get());
    let load = if read == 3 {
        format!("{:.2} {:.2} {:.2}", load[0], load[1], load[2])
    } else {
        "unreadable".to_owned()
    };
    format!(
        "os={} cores={cores} load1/5/15={load} niceness={niceness}",
        std::env::consts::OS
    )
}

/// Run alone: `cargo test -p tekstide-core --lib
/// runtime::terminal::tests::exit_deadline::the_real_exit_sweep_over_ten_sessions
/// -- --exact --ignored --nocapture`.
#[test]
#[ignore = "a measurement: run it alone with --exact --ignored --nocapture"]
fn the_real_exit_sweep_over_ten_sessions() {
    let trials = std::env::var(TRIALS_VARIABLE)
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(TRIALS);
    eprintln!(
        "EXIT-DEADLINE start: {} trials of {SESSIONS} sessions each way; {}",
        trials,
        machine()
    );

    for (label, jobs_ignore_hup) in [("jobs-ignoring-HUP", true), ("idle-shells", false)] {
        let results: Vec<Trial> = (0..trials).map(|n| trial(jobs_ignore_hup, n)).collect();
        report(label, &results);
        // The one assertion: the sweep saw the ten sessions this trial made and nobody else's.
        for (number, result) in results.iter().enumerate() {
            assert!(
                !result.registry_unavailable && result.sessions == SESSIONS,
                "{label} trial {number}: the sweep saw {} sessions (registry unavailable: {}), \
                 not the {SESSIONS} this trial started; run this test alone",
                result.sessions,
                result.registry_unavailable
            );
        }
    }
    eprintln!("EXIT-DEADLINE end: {}", machine());
}
