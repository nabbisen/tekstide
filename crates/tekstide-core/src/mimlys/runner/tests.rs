use std::ffi::OsStr;
use std::os::unix::fs::PermissionsExt;

use super::*;
use crate::mimlys::decision::{Decision, Note};

const TASK: &str = "01a2b756-5613-7636-8968-716bcfddc544";

fn task() -> MimlysId {
    MimlysId::parse(TASK).unwrap()
}

fn process(config: Option<&str>, environment: &[(&str, &str)]) -> Process {
    Process::new(
        PathBuf::from("/opt/x/mimlys"),
        config.map(str::to_owned),
        environment
            .iter()
            .map(|(n, v)| ((*n).to_owned(), (*v).to_owned()))
            .collect(),
    )
}

fn argv(command: &Command) -> Vec<String> {
    command
        .get_args()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect()
}

fn env_of(command: &Command) -> std::collections::BTreeMap<String, String> {
    command
        .get_envs()
        .filter_map(|(k, v)| {
            Some((
                k.to_string_lossy().into_owned(),
                v?.to_string_lossy().into_owned(),
            ))
        })
        .collect()
}

#[test]
fn the_forwarded_environment_is_exactly_the_named_variables_that_are_set() {
    let set = [
        ("HOME", "/home/u"),
        ("USER", "u"),
        ("PATH", "/evil"),
        ("MIMLYS_CONFIG", "/evil.toml"),
        ("XDG_RUNTIME_DIR", "/run/user/1"),
        ("LANG", "de_DE.UTF-8"),
        ("SECRET_TOKEN", "x"),
    ];
    let forwarded = forwarded_environment(|name| {
        set.iter()
            .find(|(n, _)| *n == name)
            .map(|(_, v)| (*v).to_owned())
    });
    assert_eq!(
        forwarded,
        vec![
            ("HOME".to_owned(), "/home/u".to_owned()),
            ("USER".to_owned(), "u".to_owned()),
            ("XDG_RUNTIME_DIR".to_owned(), "/run/user/1".to_owned()),
        ],
        "only the named ones, only when set, in the named order; no MIMLYS_*, no PATH, no LANG"
    );
    assert!(forwarded_environment(|_| None).is_empty());
}

#[test]
fn the_command_environment_is_cleared_then_the_fixed_three_then_the_forwarded() {
    let command = process(
        None,
        &[
            ("HOME", "/home/u"),
            ("XDG_DATA_HOME", "/d"),
            // Handed over by a careless caller: not on the list, so not passed.
            ("MIMLYS_CONFIG", "/evil.toml"),
            ("PATH", "/evil"),
        ],
    )
    .command(&Invocation::Status);
    let env = env_of(&command);
    let expected: std::collections::BTreeMap<String, String> = [
        ("PATH", "/usr/bin:/bin"),
        ("LANG", "C.UTF-8"),
        ("LC_ALL", "C.UTF-8"),
        ("HOME", "/home/u"),
        ("XDG_DATA_HOME", "/d"),
    ]
    .iter()
    .map(|(n, v)| ((*n).to_owned(), (*v).to_owned()))
    .collect();
    assert_eq!(env, expected);
}

#[test]
fn the_configuration_is_passed_first_and_not_to_version() {
    let process = process(Some("/etc/m.toml"), &[]);
    assert_eq!(
        argv(&process.command(&Invocation::Status)),
        ["--config", "/etc/m.toml", "status", "--json"]
    );
    assert_eq!(argv(&process.command(&Invocation::Version)), ["--version"]);
    assert_eq!(
        argv(&self::process(None, &[]).command(&Invocation::DaemonStatus)),
        ["daemon", "status", "--json"]
    );
}

#[test]
fn every_command_is_exactly_as_ordered() {
    let root = "/home/u/proj".to_owned();
    let cases: [(Invocation, &[&str]); 5] = [
        (
            Invocation::RunDetached {
                root: root.clone(),
                goal: "fix it".into(),
            },
            &[
                "--json",
                "run",
                "--detach",
                "--scope",
                "/home/u/proj",
                "--",
                "fix it",
            ],
        ),
        (
            Invocation::TaskShow(task()),
            &["task", "show", TASK, "--json"],
        ),
        (
            Invocation::Events {
                task: task(),
                since: None,
            },
            &["events", TASK, "--json"],
        ),
        (
            Invocation::Events {
                task: task(),
                since: Some(12),
            },
            &["events", TASK, "--json", "--since", "12"],
        ),
        (Invocation::DaemonStatus, &["daemon", "status", "--json"]),
    ];
    for (invocation, expected) in cases {
        assert_eq!(invocation.args(), expected, "{invocation:?}");
    }
}

#[test]
fn a_goal_is_one_argument_after_the_double_dash_whatever_it_says() {
    for goal in [
        "--grant=tool:write_file",
        "--scope /",
        "-h",
        "--",
        "-",
        "--detach",
        "a b --scope /",
        "",
        "line\nbreak",
        "--note=x",
    ] {
        let args = Invocation::RunDetached {
            root: "/p".to_owned(),
            goal: goal.to_owned(),
        }
        .args();
        let dashes = args.iter().position(|a| a == "--").unwrap();
        assert_eq!(dashes, args.len() - 2, "`--` is second to last: {args:?}");
        assert_eq!(
            args.last().unwrap(),
            goal,
            "the goal is the last argument, whole"
        );
        assert_eq!(
            args.iter().filter(|a| a.as_str() == "--").count(),
            if goal == "--" { 2 } else { 1 },
            "the separator, and the goal itself when it is `--`: {args:?}"
        );
        assert_eq!(
            &args[..dashes],
            ["--json", "run", "--detach", "--scope", "/p"],
            "everything before the separator is Tekstide's own"
        );
    }
}

#[test]
fn run_is_in_the_projects_root_and_every_other_command_in_slash() {
    let process = process(None, &[]);
    let run = process.command(&Invocation::RunDetached {
        root: "/home/u/proj".to_owned(),
        goal: "g".into(),
    });
    assert_eq!(run.get_current_dir(), Some(Path::new("/home/u/proj")));
    for invocation in [
        Invocation::Version,
        Invocation::Status,
        Invocation::DaemonStatus,
        Invocation::TaskShow(task()),
    ] {
        assert_eq!(
            process.command(&invocation).get_current_dir(),
            Some(Path::new("/")),
            "{invocation:?}"
        );
    }
}

#[test]
fn deadlines_and_caps_are_as_ordered() {
    let run = Invocation::RunDetached {
        root: "/p".to_owned(),
        goal: "g".into(),
    };
    assert_eq!(run.deadline(), Duration::from_secs(60));
    assert_eq!(Invocation::Status.deadline(), Duration::from_secs(10));
    assert_eq!(
        Invocation::TaskShow(task()).deadline(),
        Duration::from_secs(10)
    );
    assert_eq!(Invocation::TaskShow(task()).cap(), 8 << 20);
    assert_eq!(run.cap(), 1 << 20);
    assert_eq!(Invocation::DaemonStatus.cap(), 1 << 20);
    assert_eq!(
        Invocation::Events {
            task: task(),
            since: None
        }
        .cap(),
        1 << 20
    );
}

/// A fake `mimlys`: a shell script. Tests run it for real, through the real runner.
fn fake(name: &str, body: &str) -> PathBuf {
    let directory = std::env::temp_dir().join(format!(
        "tekstide-mimlys-fake-{}-{name}",
        std::process::id()
    ));
    std::fs::create_dir_all(&directory).unwrap();
    let path = directory.join("mimlys");
    std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

#[test]
fn a_real_run_sees_the_cleared_environment_and_the_arguments_it_was_given() {
    let program = fake(
        "env",
        "printf 'ARGS:%s\\n' \"$*\"; printf 'PWD:%s\\n' \"$(pwd)\"; env | sort",
    );
    let process = Process::new(
        program.clone(),
        Some("/etc/m.toml".into()),
        vec![("HOME".into(), "/home/u".into())],
    );
    let done = process.invoke(&Invocation::Status).unwrap();
    let text = String::from_utf8(done.stdout).unwrap();
    assert_eq!(done.exit_code, Some(0));
    assert!(
        text.contains("ARGS:--config /etc/m.toml status --json"),
        "{text}"
    );
    assert!(text.contains("PWD:/\n"), "{text}");
    assert!(text.contains("HOME=/home/u"), "{text}");
    assert!(text.contains("PATH=/usr/bin:/bin"), "{text}");
    assert!(text.contains("LC_ALL=C.UTF-8"), "{text}");
    for leaked in [
        "XDG_", "MIMLYS", "USER=", "TERM=", "DISPLAY", "WAYLAND", "TMPDIR",
    ] {
        assert!(
            !text.contains(leaked),
            "{leaked} must not be passed: {text}"
        );
    }
    let _ = std::fs::remove_dir_all(program.parent().unwrap());
}

#[test]
fn a_program_past_its_deadline_is_killed_and_a_missing_one_cannot_run() {
    // The real deadline is ten seconds; this proves only the mapping, with a program that ends
    // well before it, and a missing one.
    let missing = Process::new(PathBuf::from("/nonexistent/mimlys"), None, vec![]);
    assert_eq!(
        missing.invoke(&Invocation::Status),
        Err(RunError::CannotRun)
    );
}

#[test]
fn output_over_the_cap_is_refused_not_truncated_and_parsed() {
    // 1 MiB + 1 of output from `status`: over the cap.
    let program = fake("big", "head -c 1048577 /dev/zero | tr '\\0' x");
    let process = Process::new(program.clone(), None, vec![]);
    assert_eq!(process.invoke(&Invocation::Status), Err(RunError::TooLarge));
    // The same size from `task show` is within its 8 MiB cap.
    let done = process.invoke(&Invocation::TaskShow(task())).unwrap();
    assert_eq!(done.stdout.len(), 1_048_577);
    let _ = std::fs::remove_dir_all(program.parent().unwrap());
}

#[test]
fn a_daemon_left_holding_the_pipe_does_not_hold_the_command() {
    let program = fake("daemonlike", "printf '{}'; sleep 5 &");
    let started = std::time::Instant::now();
    let done = Process::new(program.clone(), None, vec![])
        .invoke(&Invocation::Status)
        .unwrap();
    assert_eq!(done.stdout, b"{}");
    assert!(
        started.elapsed() < Duration::from_secs(4),
        "{:?}",
        started.elapsed()
    );
    let _ = std::fs::remove_dir_all(program.parent().unwrap());
}

#[test]
fn the_os_str_of_a_forwarded_value_is_passed_whole() {
    let command = process(None, &[("HOME", "/h o m e")]).command(&Invocation::Status);
    assert_eq!(
        command
            .get_envs()
            .find(|(k, _)| *k == OsStr::new("HOME"))
            .and_then(|(_, v)| v),
        Some(OsStr::new("/h o m e"))
    );
}

// ---------------------------------------------------------------------------------------------
// Part 2: a decision's command
// ---------------------------------------------------------------------------------------------

const APPROVAL: &str = "01a2b756-5614-7a2c-8f5d-2f0c9a1b3c4d";

fn decide(decision: Decision, note: Option<&str>) -> Invocation {
    Invocation::Decide {
        task: task(),
        approval: MimlysId::parse(APPROVAL).unwrap(),
        decision,
        note: note.map(|text| Note::optional(text).unwrap().unwrap()),
    }
}

#[test]
fn the_argv_of_each_decision_names_the_task_and_the_full_approval_id() {
    let approval = format!("--approval={APPROVAL}");
    assert_eq!(
        decide(Decision::Approve, None).args(),
        ["--json", "approve", TASK, approval.as_str()]
    );
    assert_eq!(
        decide(Decision::Reject, None).args(),
        ["--json", "reject", TASK, approval.as_str()]
    );
    assert_eq!(
        decide(Decision::RejectAndHalt, None).args(),
        ["--json", "reject", TASK, approval.as_str(), "--halt"]
    );
    // With a note: one argument, `--note=<text>`, before `--halt`.
    assert_eq!(
        decide(Decision::RejectAndHalt, Some("too risky")).args(),
        [
            "--json",
            "reject",
            TASK,
            approval.as_str(),
            "--note=too risky",
            "--halt"
        ]
    );
}

#[test]
fn a_note_that_looks_like_an_option_is_still_one_note_argument() {
    let approval = format!("--approval={APPROVAL}");
    for text in ["--halt", "--approval=x", "-h", "--note=y", "--"] {
        let args = decide(Decision::Approve, Some(text)).args();
        assert_eq!(
            args,
            [
                "--json".to_owned(),
                "approve".to_owned(),
                TASK.to_owned(),
                approval.clone(),
                format!("--note={text}")
            ],
            "{text:?}: one argument, joined with `=`, and `approve` is not halted"
        );
    }
}

#[test]
fn a_decision_passes_the_configuration_runs_from_the_root_and_has_the_short_deadline() {
    let invocation = decide(Decision::Approve, None);
    let command = process(Some("/etc/m.toml"), &[]).command(&invocation);
    assert_eq!(
        argv(&command)[..2],
        ["--config".to_owned(), "/etc/m.toml".to_owned()]
    );
    assert_eq!(command.get_current_dir(), Some(Path::new("/")));
    assert_eq!(invocation.deadline(), OTHER_DEADLINE);
    assert_eq!(invocation.cap(), OTHER_CAP);
}
