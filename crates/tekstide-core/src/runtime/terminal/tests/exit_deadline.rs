//! RFC-081 slice B, rounds 2 and 3: **a measurement, not a test.** How long the real exit sweep
//! takes over ten sessions, in how many trials it does not confirm one of them, and whether an
//! unconfirmed session was already ending or really still alive.
//!
//! The window close calls `sweep_all_live_sessions_for_exit_detailed()` once for every pane. Its
//! deadline is `EXIT_HANGUP_GRACE` + `EXIT_SWEEP_DEADLINE` (3.2 s; it was 1.2 s when round 2
//! measured), and a session it has not confirmed by then is what D5 reports as *"Some processes
//! may still be running"*. This measures that call, with the production constants, and changes
//! none of them. **For every session it does not confirm**, the leader and the job (the session's
//! two processes) are polled every 10 ms for up to 10 s after the sweep returned: how long after
//! the return each was gone, or what `ps` says about it if it was still there. A process that was
//! gone at the first poll reads as 0 ms.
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
/// How long after the sweep returns the processes are watched.
const WATCH: Duration = Duration::from_secs(10);
const POLL: Duration = Duration::from_millis(10);

/// One trial: ten terminals, the real sweep, and what it found.
struct Trial {
    sweep: Duration,
    sessions: usize,
    unconfirmed: usize,
    registry_unavailable: bool,
    /// Jobs still alive `WATCH` after the sweep returned, whether their session was confirmed or
    /// not.
    jobs_alive_afterwards: usize,
    /// One line for each session not confirmed, and for each job that outlived a confirmed one.
    findings: Vec<String>,
}

/// One terminal of a trial: its session's leader, and its job if the trial has jobs.
struct Session {
    leader: libc::pid_t,
    job: Option<libc::pid_t>,
    leader_gone: Option<Duration>,
    job_gone: Option<Duration>,
}

impl Session {
    fn new(leader: libc::pid_t, job: Option<libc::pid_t>) -> Self {
        Self {
            leader,
            job,
            leader_gone: None,
            job_gone: None,
        }
    }

    /// Notes each process that is no longer alive, with how long after the sweep that was seen.
    /// Answers whether both are gone.
    fn poll(&mut self, since_sweep: Instant) -> bool {
        let gone = |pid: libc::pid_t| !crate::runtime::terminal::process_is_alive(pid as u32);
        if self.leader_gone.is_none() && gone(self.leader) {
            self.leader_gone = Some(since_sweep.elapsed());
        }
        if self.job_gone.is_none() && self.job.is_some_and(gone) {
            self.job_gone = Some(since_sweep.elapsed());
        }
        self.leader_gone.is_some() && (self.job.is_none() || self.job_gone.is_some())
    }

    fn describe(pid: libc::pid_t, gone: Option<Duration>) -> String {
        match gone {
            Some(after) => format!("gone after {:.0} ms", milliseconds(after)),
            None => format!(
                "still alive after {} s, ps says: {}",
                WATCH.as_secs(),
                describe_process(pid)
            ),
        }
    }

    fn finding(&self) -> String {
        let job = self.job.map_or_else(
            || "none".to_owned(),
            |job| Self::describe(job, self.job_gone),
        );
        format!(
            "job {job}; leader {}",
            Self::describe(self.leader, self.leader_gone)
        )
    }
}

fn idle_shell(name: &str) -> (CleanupOnDrop, TerminalRuntime, libc::pid_t) {
    let root = CleanupOnDrop(test_root(name));
    let project = project_session(ProjectId::for_test(1), &root);
    let spec = TerminalLaunchSpec::plain_shell(project.id().clone(), "Shell", &*root, "/bin/sh");
    let mut runtime = TerminalRuntime::new();
    let (terminal, _) = runtime
        .launch_project_shell(&project, spec)
        .expect("plain shell launch should succeed");
    let handle = TerminalRuntimeHandle::new(terminal.id.clone(), project.id().clone());
    launch::wait_for_shell_ready(&mut runtime, &handle);
    let session = runtime
        .live_session_id(&terminal.id)
        .expect("a just-launched terminal has a session");
    (root, runtime, session)
}

fn trial(jobs_ignore_hup: bool, number: usize) -> Trial {
    let kind = if jobs_ignore_hup { "hup" } else { "idle" };
    let mut keep_alive = Vec::new();
    let mut sessions = Vec::new();
    for index in 0..SESSIONS {
        let name = format!("exit-measure-{kind}-{number}-{index}");
        if jobs_ignore_hup {
            let (root, runtime, _handle, leader, job) = shell_with_a_hup_immune_job(&name);
            sessions.push(Session::new(leader, Some(job)));
            keep_alive.push((root, runtime));
        } else {
            let (root, runtime, leader) = idle_shell(&name);
            sessions.push(Session::new(leader, None));
            keep_alive.push((root, runtime));
        }
    }

    let started = Instant::now();
    let detail = exit::sweep_all_live_sessions_for_exit_detailed();
    let sweep = started.elapsed();

    let returned = Instant::now();
    loop {
        // Every session is polled on every round (no short-circuit), so that each process's time
        // is read at the poll that first saw it gone.
        let mut all_gone = true;
        for session in &mut sessions {
            all_gone &= session.poll(returned);
        }
        if all_gone || returned.elapsed() >= WATCH {
            break;
        }
        std::thread::sleep(POLL);
    }

    let mut findings = Vec::new();
    for session in &sessions {
        let unconfirmed = detail.unconfirmed_sessions.contains(&session.leader);
        let job_survived = session.job.is_some() && session.job_gone.is_none();
        if unconfirmed || job_survived {
            findings.push(format!(
                "{} session {}: {}",
                if unconfirmed {
                    "UNCONFIRMED"
                } else {
                    "confirmed, yet a job survived:"
                },
                session.leader,
                session.finding()
            ));
        }
    }
    let jobs_alive_afterwards = sessions
        .iter()
        .filter(|session| session.job.is_some() && session.job_gone.is_none())
        .count();
    // Anything still alive is killed, so a trial never leaves a job behind.
    for session in &sessions {
        if let Some(job) = session.job
            && session.job_gone.is_none()
            && crate::runtime::terminal::process_is_alive(job as u32)
        {
            // SAFETY: a positive pid that a child of this test reported as its own job.
            unsafe { libc::kill(job, libc::SIGKILL) };
        }
    }
    drop(keep_alive);

    Trial {
        sweep,
        sessions: detail.report.sessions,
        unconfirmed: detail.report.unconfirmed,
        registry_unavailable: detail.report.registry_unavailable,
        jobs_alive_afterwards,
        findings,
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
    let over_old = times.iter().filter(|ms| **ms > 1200.0).count();
    let over_deadline = times.iter().filter(|ms| **ms > 3200.0).count();
    let listed = times
        .iter()
        .map(|ms| format!("{ms:.0}"))
        .collect::<Vec<_>>()
        .join(" ");
    eprintln!("EXIT-DEADLINE {label}: trials={}", trials.len());
    eprintln!(
        "EXIT-DEADLINE {label}: trials_with_an_unconfirmed_session={with_unconfirmed} \
         unconfirmed_sessions={unconfirmed_sessions} of {swept} swept; \
         jobs_still_alive_{}s_after={survivors}; sweeps_over_1200ms={over_old} \
         sweeps_over_3200ms={over_deadline}",
        WATCH.as_secs()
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
        for finding in &t.findings {
            eprintln!("EXIT-DEADLINE {label}: trial {number}: {finding}");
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
