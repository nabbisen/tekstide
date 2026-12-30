//! RFC-082 slice A, Part 1 (review 772): **Tekstide's own runner against the real mimlys.**
//!
//! Every test here is `#[ignore]`: `cargo test` skips them, and the CI job named
//! `mimlys-end-to-end` runs them with `--ignored` after it has downloaded, checked and unpacked
//! mimlys 0.16.0. They need a real program, named by `TEKSTIDE_MIMLYS_BIN`.
//!
//! **A test that cannot find the program fails; it does not skip.** A skip would let a CI job
//! that lost its download report green.
//!
//! Each test makes a laboratory of its own: a throwaway `HOME`, a data directory, a project and a
//! configuration with mimlys's *fake* backend (a script, no model), and starts and stops its own
//! daemon. **Nothing outside that directory is read or written, and nothing is left running**: the
//! daemon is stopped when the laboratory is dropped, a failed test included.
//!
//! The environment the runner passes is the one `process_environment` builds: from the
//! laboratory's own variables, through `forwarded_environment`, the same function Tekstide uses.
//! Only `HOME` is set, so mimlys's socket is found *through* `HOME`: a runner that dropped it from
//! what it forwards would find no daemon.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use tekstide_core::mimlys::MimlysId;
use tekstide_core::mimlys::documents::Waiting;
use tekstide_core::mimlys::runner::{
    Completed, Invocation, Mimlys, Process, RunError, forwarded_environment,
};
use tekstide_core::mimlys::steps::{self, Failure, Start};

/// The real program. **Fails** when it is not named.
fn mimlys_binary() -> PathBuf {
    let named = std::env::var("TEKSTIDE_MIMLYS_BIN").expect(
        "TEKSTIDE_MIMLYS_BIN must name the real mimlys program: these tests fail, they do not \
         skip, when it is not set",
    );
    let path = PathBuf::from(named);
    assert!(
        path.is_absolute() && path.is_file(),
        "TEKSTIDE_MIMLYS_BIN is not an absolute path to a file: {}",
        path.display()
    );
    path
}

struct Lab {
    base: PathBuf,
    root: PathBuf,
    config: PathBuf,
    home: PathBuf,
    program: PathBuf,
}

impl Lab {
    fn root_str(&self) -> &str {
        self.root.to_str().expect("the lab's root is valid UTF-8")
    }

    /// A laboratory in a short path (a socket path has a length limit). `serve` is mimlys's own
    /// `[runtime] serve` value; `script` is the fake backend's script.
    fn new(name: &str, serve: &str, script: &str) -> Self {
        let program = mimlys_binary();
        let base = std::env::temp_dir().join(format!("tkm{}{}", std::process::id(), name));
        let _ = std::fs::remove_dir_all(&base);
        for dir in ["home", "data", "proj"] {
            std::fs::create_dir_all(base.join(dir)).expect("laboratory directory");
        }
        let root = std::fs::canonicalize(base.join("proj")).expect("canonical project root");
        let home = std::fs::canonicalize(base.join("home")).expect("canonical home");
        std::fs::write(root.join("greeting.txt"), "Hello, wrold!\n").expect("a file");
        std::fs::write(base.join("script.json"), script).expect("the fake backend's script");
        let config = base.join("config.toml");
        std::fs::write(
            &config,
            format!(
                "config_version = 2\n\n[runtime]\ndata_dir = \"{data}\"\nserve = \"{serve}\"\n\n\
                 [backends.default]\nkind = \"fake\"\nscript = \"{script}\"\n\n\
                 [policy.profiles.read_only]\napproval_tools = [\"write_file\"]\n\n\
                 [policy.profiles.workspace]\napproval_tools = [\"write_file\"]\n",
                data = base.join("data").display(),
                script = base.join("script.json").display(),
            ),
        )
        .expect("the configuration");
        Self {
            base,
            root,
            config,
            home,
            program,
        }
    }

    /// Tekstide's runner, with the environment Tekstide would build from the laboratory's own.
    fn runner(&self) -> Process {
        let home = self.home.display().to_string();
        let environment = forwarded_environment(|name| (name == "HOME").then(|| home.clone()));
        Process::new(
            self.program.clone(),
            Some(self.config.display().to_string()),
            environment,
        )
    }

    /// One of mimlys's own commands, as a person would run it: **not** through Tekstide's runner.
    fn own(&self, args: &[&str]) -> String {
        let output = Command::new(&self.program)
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env("HOME", &self.home)
            .arg("--config")
            .arg(&self.config)
            .args(args)
            .current_dir("/")
            .output()
            .expect("mimlys runs");
        String::from_utf8_lossy(&output.stdout).into_owned()
    }

    fn start_daemon(&self) {
        let answer = self.own(&["--json", "daemon", "start"]);
        assert!(
            answer.contains("\"running\":true"),
            "daemon start: {answer}"
        );
    }
}

impl Drop for Lab {
    fn drop(&mut self) {
        let _ = self.own(&["--json", "daemon", "stop"]);
        let _ = std::fs::remove_dir_all(&self.base);
    }
}

fn long_content() -> String {
    // Longer than any card line: every argument is shown in full.
    "0123456789abcdef".repeat(400)
}

/// The fake backend's script is one list for the whole daemon, in the order tasks ask: **a task
/// started before another uses the first step**, so the action is there twice, once for a control
/// task and once for the one under test.
fn approval_script(content: &str) -> String {
    let act = format!(
        "{{\"decision\":\"act\",\"tool\":\"write_file\",\"arguments\":{{\"path\":\"greeting.txt\",\
         \"content\":\"{content}\"}},\"reason\":\"fix the spelling\\nsecond line\"}}"
    );
    format!("[{act},{act},{{\"decision\":\"complete\",\"summary\":\"done\"}}]")
}

/// Polls as Tekstide does, until the task waits on an approval or the time is up.
fn follow_to_approval(
    runner: &dyn Mimlys,
    task: &MimlysId,
    first: steps::Following,
) -> tekstide_core::mimlys::documents::ApprovalCard {
    // The fake backend is quick: the task may already wait when it is first read.
    if let Waiting::Approval(Some(card)) = first.view.waiting {
        return card;
    }
    let mut cursor = first.cursor;
    let until = Instant::now() + Duration::from_secs(30);
    while Instant::now() < until {
        let polled = steps::poll(runner, task, cursor).expect("a poll");
        cursor = polled.cursor;
        if let Some(view) = polled.view
            && let Waiting::Approval(Some(card)) = view.waiting
        {
            return card;
        }
        std::thread::sleep(Duration::from_millis(300));
    }
    panic!("the task never waited on an approval within 30 s");
}

#[test]
#[ignore = "needs the real mimlys: run by the mimlys-end-to-end CI job"]
fn a_started_task_is_followed_to_an_approval_and_the_card_is_whole() {
    let content = long_content();
    let lab = Lab::new("a", "manual", &approval_script(&content));
    lab.start_daemon();
    let runner = lab.runner();

    // No grant was made by the goal: the task holds exactly the grants a task with an ordinary
    // goal holds (its profile's tools), no more and no fewer.
    let granted = |task: &MimlysId| -> Vec<String> {
        let shown = lab.own(&["task", "show", task.as_str(), "--json"]);
        let document: serde_json::Value = serde_json::from_str(&shown).expect("task show is JSON");
        let mut kinds: Vec<String> = document["grants"]
            .as_array()
            .expect("grants is a list")
            .iter()
            .map(|grant| grant["kind"].to_string())
            .collect();
        kinds.sort();
        kinds
    };
    let control = match steps::start_task(&runner, lab.root_str(), "fix the greeting") {
        Start::Made { task, .. } => task,
        other => panic!("the control task was not started: {other:?}"),
    };
    // mimlys refuses a second task that waits in an overlapping scope: the control ends first.
    let control_grants = granted(&control);
    let _ = lab.own(&["--json", "task", "cancel", control.as_str()]);

    // The goal reads as an option; after `--` it is only text.
    let goal = "--grant=tool:write_file";
    let Start::Made {
        task,
        follow,
        daemon_replaced,
    } = steps::start_task(&runner, lab.root_str(), goal)
    else {
        panic!("the task was not started");
    };
    assert_eq!(daemon_replaced, None, "no other daemon ran");
    let following = follow.expect("the task is followed");
    assert_eq!(following.view.goal, goal, "mimlys holds the literal goal");
    assert_eq!(
        Path::new(&following.view.scope_root),
        lab.root,
        "the task is recorded for the project's canonical root"
    );

    assert!(
        !granted(&task).is_empty(),
        "a task holds its profile's grants"
    );
    assert_eq!(
        granted(&task),
        control_grants,
        "a goal that looks like a grant granted nothing more than an ordinary goal does"
    );

    // Following sees the request, and the card is read from `task show`.
    let card = follow_to_approval(&runner, &task, following);
    let events = lab.own(&["events", task.as_str(), "--json"]);
    assert!(
        events.contains("approval.requested"),
        "the event stream names the request: {events}"
    );
    assert_eq!(card.approval_id.as_str().len(), 36, "the full approval id");
    let content_argument = card
        .arguments
        .iter()
        .find(|argument| argument.name == "content")
        .expect("the content argument");
    assert_eq!(
        // mimlys gives an argument's value as the JSON text of it: a string has its quotes.
        content_argument.value,
        format!("\"{content}\""),
        "the argument is whole: nothing is cut"
    );
    assert!(
        card.arguments
            .iter()
            .any(|argument| argument.name == "path")
    );
    assert_eq!(
        card.model_reason.as_deref(),
        Some("fix the spelling\nsecond line"),
        "the model's own words, line break kept"
    );
}

#[test]
#[ignore = "needs the real mimlys: run by the mimlys-end-to-end CI job"]
fn with_no_daemon_nothing_is_sent_and_no_task_is_made() {
    let lab = Lab::new("b", "manual", &approval_script("x"));
    let runner = lab.runner();
    let started = steps::start_task(&runner, lab.root_str(), "fix the greeting");
    assert_eq!(started, Start::NotSent(Failure::DaemonNotRunning));
    let listed = lab.own(&["--json", "task", "list"]);
    assert_eq!(listed.trim(), "[]", "nothing was started: {listed}");
}

/// Stops the daemon between the check and the command, as `on_demand` serving allows: mimlys
/// then starts a new one for the command.
struct StopsDaemonBeforeRun<'a> {
    inner: &'a Process,
    lab: &'a Lab,
    stopped: std::cell::Cell<bool>,
}

impl Mimlys for StopsDaemonBeforeRun<'_> {
    fn invoke(&self, invocation: &Invocation) -> Result<Completed, RunError> {
        if matches!(invocation, Invocation::RunDetached { .. }) && !self.stopped.replace(true) {
            let _ = self.lab.own(&["--json", "daemon", "stop"]);
        }
        self.inner.invoke(invocation)
    }
}

#[test]
#[ignore = "needs the real mimlys: run by the mimlys-end-to-end CI job"]
fn under_on_demand_a_daemon_started_in_between_is_said() {
    let lab = Lab::new("c", "on_demand", &approval_script("x"));
    lab.start_daemon();
    let real = lab.runner();
    let racing = StopsDaemonBeforeRun {
        inner: &real,
        lab: &lab,
        stopped: std::cell::Cell::new(false),
    };
    let Start::Made {
        daemon_replaced, ..
    } = steps::start_task(&racing, lab.root_str(), "fix the greeting")
    else {
        panic!("the task was not started");
    };
    assert!(
        daemon_replaced.is_some(),
        "mimlys started a new daemon, and Tekstide says so"
    );
}

// ---------------------------------------------------------------------------------------------
// Part 2 (review 773): answering
// ---------------------------------------------------------------------------------------------

use tekstide_core::mimlys::decision::{Decision, Note};
use tekstide_core::mimlys::documents::ApprovalCard;
use tekstide_core::mimlys::steps::{Decided, Sent};

/// A lab with a daemon, a task started and followed to its first request.
fn lab_with_a_request(name: &str) -> (Lab, MimlysId, ApprovalCard) {
    let lab = Lab::new(name, "manual", &approval_script("Hello, world!"));
    lab.start_daemon();
    let runner = lab.runner();
    let Start::Made { task, follow, .. } =
        steps::start_task(&runner, lab.root_str(), "fix the greeting")
    else {
        panic!("the task was not started");
    };
    let card = follow_to_approval(&runner, &task, follow.expect("followed"));
    (lab, task, card)
}

fn decide(
    runner: &dyn Mimlys,
    task: &MimlysId,
    approval: &MimlysId,
    decision: Decision,
    note: Option<&str>,
) -> Decided {
    let daemon = steps::require_daemon(runner).expect("a daemon answers");
    steps::send_decision(
        runner,
        daemon,
        task,
        approval,
        decision,
        note.map(|text| Note::optional(text).unwrap().unwrap()),
    )
}

/// `task show`'s state word, read by mimlys's own command.
fn state_of(lab: &Lab, task: &MimlysId) -> String {
    let shown = lab.own(&["task", "show", task.as_str(), "--json"]);
    let document: serde_json::Value = serde_json::from_str(&shown).expect("task show is JSON");
    document["task"]["state"]
        .as_str()
        .expect("a state")
        .to_owned()
}

/// mimlys runs the action after the decision, on its own, and goes on to the model's next step: the
/// fake backend's script holds the action twice, so the task then asks again, under a new id.
/// True when the task has moved past `old` (a new request, or the end), up to 20 s.
fn moved_past(lab: &Lab, task: &MimlysId, old: &MimlysId) -> bool {
    let until = Instant::now() + Duration::from_secs(20);
    while Instant::now() < until {
        let shown = lab.own(&["task", "show", task.as_str(), "--json"]);
        let document: serde_json::Value = serde_json::from_str(&shown).expect("task show is JSON");
        let state = document["task"]["state"].as_str().unwrap_or_default();
        let pending = document["pending_approval"]["approval_id"].as_str();
        if state == "completed" || pending.is_some_and(|id| id != old.as_str()) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    false
}

#[test]
#[ignore = "needs the real mimlys: run by the mimlys-end-to-end CI job"]
fn approve_completes_the_action() {
    let (lab, task, card) = lab_with_a_request("d");
    let runner = lab.runner();
    let decided = decide(&runner, &task, &card.approval_id, Decision::Approve, None);
    assert_eq!(decided.sent, Sent::Applied, "mimlys took the decision");
    assert_eq!(decided.daemon_replaced, None);
    // The action ran: the task went on to its next step. (The project's own file is the task's
    // private copy's business until a promotion.)
    assert!(
        moved_past(&lab, &task, &card.approval_id),
        "approving ran the action and the task went on: {}",
        state_of(&lab, &task)
    );
}

#[test]
#[ignore = "needs the real mimlys: run by the mimlys-end-to-end CI job"]
fn a_grant_from_a_second_process_then_approve_with_the_old_id_is_decided_elsewhere() {
    let (lab, task, card) = lab_with_a_request("e");
    let runner = lab.runner();
    // A second shell grants a tool: mimlys asks the request again under a new id (review 770, Q4).
    let granted = lab.own(&["--json", "grant", task.as_str(), "tool", "read_file"]);
    assert!(
        !granted.contains("\"error\""),
        "the grant was made: {granted}"
    );

    let decided = decide(&runner, &task, &card.approval_id, Decision::Approve, None);
    assert_eq!(
        decided.sent,
        Sent::DecidedElsewhere,
        "the old id decides nothing"
    );
    // `task show` was read again: the new card is shown, under a new id.
    let now = decided
        .task
        .expect("the task is read again")
        .expect("and is readable");
    match now.waiting {
        Waiting::Approval(Some(new_card)) => {
            assert_ne!(new_card.approval_id, card.approval_id, "a new request");
        }
        other => panic!("the task should wait for the new request: {other:?}"),
    }
    assert_eq!(
        state_of(&lab, &task),
        "waiting_user",
        "the old id decided nothing: the task still waits, for the new request"
    );
}

#[test]
#[ignore = "needs the real mimlys: run by the mimlys-end-to-end CI job"]
fn two_decisions_at_once_from_two_runners_decide_exactly_once() {
    let (lab, task, card) = lab_with_a_request("f");
    let barrier = std::sync::Barrier::new(2);
    let outcomes: Vec<Sent> = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..2)
            .map(|_| {
                scope.spawn(|| {
                    let runner = lab.runner();
                    barrier.wait();
                    decide(&runner, &task, &card.approval_id, Decision::Approve, None).sent
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|handle| handle.join().expect("a runner"))
            .collect()
    });
    let applied = outcomes
        .iter()
        .filter(|sent| **sent == Sent::Applied)
        .count();
    let elsewhere = outcomes
        .iter()
        .filter(|sent| **sent == Sent::DecidedElsewhere)
        .count();
    assert_eq!(
        (applied, elsewhere),
        (1, 1),
        "one decision took, the other is decided elsewhere: {outcomes:?}"
    );
    let events = lab.own(&["events", task.as_str(), "--json"]);
    assert_eq!(
        events.matches("approval.decided").count(),
        1,
        "exactly one `approval.decided`: {events}"
    );
}

#[test]
#[ignore = "needs the real mimlys: run by the mimlys-end-to-end CI job"]
fn a_note_of_dash_dash_halt_on_approve_is_the_note_and_the_task_is_not_halted() {
    let (lab, task, card) = lab_with_a_request("g");
    let runner = lab.runner();
    let decided = decide(
        &runner,
        &task,
        &card.approval_id,
        Decision::Approve,
        Some("--halt"),
    );
    // `approve` has no `--halt` option, so mimlys would refuse it were it passed as one: it took
    // the decision, and the text was the note. (mimlys 0.16.0's `approval.decided` event names the
    // approval and the decision only; the note is not shown back, review 770 q08.)
    assert_eq!(
        decided.sent,
        Sent::Applied,
        "the note was one argument: {decided:?}"
    );
    assert!(
        moved_past(&lab, &task, &card.approval_id),
        "approved with that note, the task went on; it was not halted: {}",
        state_of(&lab, &task)
    );
}

#[test]
#[ignore = "needs the real mimlys: run by the mimlys-end-to-end CI job"]
fn reject_and_halt_halts_the_task() {
    let (lab, task, card) = lab_with_a_request("h");
    let runner = lab.runner();
    let decided = decide(
        &runner,
        &task,
        &card.approval_id,
        Decision::RejectAndHalt,
        None,
    );
    assert_eq!(decided.sent, Sent::Applied);
    assert_eq!(state_of(&lab, &task), "halted");
}

// ---------------------------------------------------------------------------------------------
// The measured cost of following (review 772): printed, not asserted.
// ---------------------------------------------------------------------------------------------

fn cpu(who: libc::c_int) -> Duration {
    // SAFETY: `getrusage` writes into the zeroed struct it is given.
    let usage = unsafe {
        let mut usage: libc::rusage = std::mem::zeroed();
        libc::getrusage(who, &mut usage);
        usage
    };
    let micros = |t: libc::timeval| t.tv_sec as u64 * 1_000_000 + t.tv_usec as u64;
    Duration::from_micros(micros(usage.ru_utime) + micros(usage.ru_stime))
}

/// One poll's cost, and a minute of the two-second tick with one task and with three: the wall time
/// of the commands, the CPU of this process, and the CPU of the commands it ran (mimlys). Run with
/// `--ignored --nocapture`; **a measurement, not a gate**.
#[test]
#[ignore = "a measurement: needs the real mimlys, run by hand with --nocapture"]
fn measure_the_cost_of_following() {
    let act = |n: usize| {
        format!(
            "{{\"decision\":\"act\",\"tool\":\"write_file\",\"arguments\":{{\"path\":\"f{n}.txt\",\
             \"content\":\"x\"}},\"reason\":\"r\"}}"
        )
    };
    let script = format!(
        "[{},{},{},{{\"decision\":\"complete\",\"summary\":\"done\"}}]",
        act(1),
        act(2),
        act(3)
    );
    let lab = Lab::new("m", "manual", &script);
    lab.start_daemon();
    let runner = lab.runner();
    let mut tasks = Vec::new();
    for n in 1..=3 {
        let root = lab.base.join(format!("p{n}"));
        std::fs::create_dir_all(&root).unwrap();
        let root = std::fs::canonicalize(root).unwrap();
        match steps::start_task(&runner, root.to_str().unwrap(), "fix the greeting") {
            Start::Made { task, follow, .. } => {
                let following = follow.expect("followed");
                tasks.push((task, following.cursor));
            }
            other => panic!("not started: {other:?}"),
        }
    }
    std::thread::sleep(Duration::from_secs(2));

    // One poll with nothing new: one `events --since` command.
    let (task, cursor) = tasks[0].clone();
    let latest = steps::poll(&runner, &task, 0)
        .expect("poll")
        .cursor
        .max(cursor);
    let before = (
        Instant::now(),
        cpu(libc::RUSAGE_SELF),
        cpu(libc::RUSAGE_CHILDREN),
    );
    let polled = steps::poll(&runner, &task, latest).expect("poll");
    let wall = before.0.elapsed();
    assert!(polled.view.is_none(), "nothing was new");
    println!(
        "ONE POLL, nothing new: wall {:.1} ms; Tekstide CPU {:.1} ms; mimlys CPU {:.1} ms",
        wall.as_secs_f64() * 1000.0,
        (cpu(libc::RUSAGE_SELF) - before.1).as_secs_f64() * 1000.0,
        (cpu(libc::RUSAGE_CHILDREN) - before.2).as_secs_f64() * 1000.0,
    );
    // One poll with something new: `events --since`, then `task show`.
    let before = (
        Instant::now(),
        cpu(libc::RUSAGE_SELF),
        cpu(libc::RUSAGE_CHILDREN),
    );
    let polled = steps::poll(&runner, &task, 0).expect("poll");
    let wall = before.0.elapsed();
    assert!(polled.view.is_some(), "something was new");
    println!(
        "ONE POLL, something new: wall {:.1} ms; Tekstide CPU {:.1} ms; mimlys CPU {:.1} ms",
        wall.as_secs_f64() * 1000.0,
        (cpu(libc::RUSAGE_SELF) - before.1).as_secs_f64() * 1000.0,
        (cpu(libc::RUSAGE_CHILDREN) - before.2).as_secs_f64() * 1000.0,
    );

    for followed in [1usize, 3] {
        let mut cursors: Vec<u64> = tasks
            .iter()
            .take(followed)
            .map(|(task, _)| steps::poll(&runner, task, 0).expect("poll").cursor)
            .collect();
        let start = (
            Instant::now(),
            cpu(libc::RUSAGE_SELF),
            cpu(libc::RUSAGE_CHILDREN),
        );
        let mut commands_wall = Duration::ZERO;
        let mut polls = 0u32;
        while start.0.elapsed() < Duration::from_secs(60) {
            let tick = Instant::now();
            for (index, (task, _)) in tasks.iter().take(followed).enumerate() {
                let one = Instant::now();
                let polled = steps::poll(&runner, task, cursors[index]).expect("poll");
                cursors[index] = polled.cursor;
                commands_wall += one.elapsed();
                polls += 1;
            }
            // The tick is every two seconds.
            let spent = tick.elapsed();
            if spent < Duration::from_secs(2) {
                std::thread::sleep(Duration::from_secs(2) - spent);
            }
        }
        let minute = start.0.elapsed();
        println!(
            "ONE MINUTE, {followed} followed: {polls} polls; wall in commands {:.2} s of {:.1} s; \
             Tekstide CPU {:.1} ms; mimlys CPU {:.1} ms",
            commands_wall.as_secs_f64(),
            minute.as_secs_f64(),
            (cpu(libc::RUSAGE_SELF) - start.1).as_secs_f64() * 1000.0,
            (cpu(libc::RUSAGE_CHILDREN) - start.2).as_secs_f64() * 1000.0,
        );
    }
}
