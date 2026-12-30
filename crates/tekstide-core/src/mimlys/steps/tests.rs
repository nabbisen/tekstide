use std::cell::RefCell;

use super::*;

const DAEMON_RUNNING: &str = include_str!("../fixtures/daemon-status-running.json");
const DAEMON_NOT_RUNNING: &str = include_str!("../fixtures/daemon-status-not-running.json");
const STATUS: &str = include_str!("../fixtures/status.json");
const RUN_DETACH: &str = include_str!("../fixtures/run-detach.json");
const TASK_SHOW_APPROVAL: &str = include_str!("../fixtures/task-show-approval.json");
const EVENTS: &str = include_str!("../fixtures/events.json");
const EVENTS_NOTHING_NEW: &str = include_str!("../fixtures/events-nothing-new.json");
const ERROR_STATE: &str = include_str!("../fixtures/error-state.json");

/// The project root the fixtures' task was started in.
const ROOT: &str = "/tmp/m772/fx/proj";

fn done(exit: i32, text: &str) -> Result<Completed, RunError> {
    Ok(Completed {
        exit_code: Some(exit),
        stdout: text.as_bytes().to_vec(),
    })
}

fn daemon_with_pid(pid: u64) -> String {
    format!("{{\"daemon\":{{\"running\":true,\"pid\":{pid}}}}}")
}

/// A fake mimlys: a function from the command to its answer, and a record of the commands.
struct Fake<F: Fn(&Invocation, usize) -> Result<Completed, RunError>> {
    answer: F,
    seen: RefCell<Vec<Invocation>>,
}

impl<F: Fn(&Invocation, usize) -> Result<Completed, RunError>> Mimlys for Fake<F> {
    fn invoke(&self, invocation: &Invocation) -> Result<Completed, RunError> {
        let index = self.seen.borrow().len();
        self.seen.borrow_mut().push(invocation.clone());
        (self.answer)(invocation, index)
    }
}

fn fake<F: Fn(&Invocation, usize) -> Result<Completed, RunError>>(answer: F) -> Fake<F> {
    Fake {
        answer,
        seen: RefCell::new(Vec::new()),
    }
}

fn kinds(seen: &[Invocation]) -> Vec<&'static str> {
    seen.iter()
        .map(|i| match i {
            Invocation::Version => "version",
            Invocation::Status => "status",
            Invocation::DaemonStatus => "daemon",
            Invocation::RunDetached { .. } => "run",
            Invocation::TaskShow(_) => "show",
            Invocation::Events { since: None, .. } => "events",
            Invocation::Events { .. } => "events-since",
            Invocation::Decide { .. } => "decide",
        })
        .collect()
}

/// The happy path: a daemon (pid 100), a run, events, a card.
fn happy(invocation: &Invocation, _index: usize) -> Result<Completed, RunError> {
    match invocation {
        Invocation::DaemonStatus => done(0, &daemon_with_pid(100)),
        Invocation::RunDetached { .. } => done(0, RUN_DETACH),
        Invocation::Events { .. } => done(0, EVENTS),
        Invocation::TaskShow(_) => done(0, TASK_SHOW_APPROVAL),
        Invocation::Status => done(0, STATUS),
        Invocation::Version => done(0, "mimlys 0.16.0\n"),
        Invocation::Decide { .. } => done(0, TASK_SHOW_APPROVAL),
    }
}

fn root() -> String {
    ROOT.to_owned()
}

#[test]
fn the_version_is_read_then_checked() {
    let ok = fake(|_, _| done(0, "mimlys 1.4.2\n"));
    assert_eq!(read_version(&ok).unwrap().to_string(), "1.4.2");

    let old = fake(|_, _| done(0, "mimlys 0.15.0\n"));
    let Err(Failure::VersionRefused { found }) = read_version(&old) else {
        panic!()
    };
    assert_eq!(found.to_string(), "0.15.0");

    let new = fake(|_, _| done(0, "mimlys 2.0.0\n"));
    assert!(matches!(
        read_version(&new),
        Err(Failure::VersionRefused { .. })
    ));

    for text in ["mimlys 0.16\n", "mimlys 0.16.0", "hello\n", ""] {
        let odd = fake(move |_, _| done(0, text));
        assert!(
            matches!(read_version(&odd), Err(Failure::VersionUnreadable { .. })),
            "{text:?}"
        );
    }
    let failing = fake(|_, _| done(2, "mimlys 0.16.0\n"));
    assert!(matches!(
        read_version(&failing),
        Err(Failure::VersionUnreadable { .. })
    ));

    let long = fake(|_, _| done(0, &"x".repeat(5_000)));
    let Err(Failure::VersionUnreadable { output }) = read_version(&long) else {
        panic!()
    };
    assert_eq!(
        output.chars().count(),
        200,
        "what it printed, cut to a line's worth"
    );
}

#[test]
fn the_tier_comes_from_status() {
    assert_eq!(read_tier(&fake(happy)).unwrap(), "full");
    let core = fake(|_, _| done(0, "{\"tier\":\"core\"}"));
    assert_eq!(read_tier(&core).unwrap(), "core");
    let refused = fake(|_, _| done(1, ERROR_STATE));
    assert!(matches!(read_tier(&refused), Err(Failure::Refused(_))));
}

#[test]
fn nothing_is_sent_without_a_daemon_that_answers() {
    let none = fake(|_, _| done(0, DAEMON_NOT_RUNNING));
    assert_eq!(
        start_task(&none, &root(), "goal"),
        Start::NotSent(Failure::DaemonNotRunning)
    );
    assert_eq!(
        kinds(&none.seen.borrow()),
        ["daemon"],
        "the status was read, nothing else was run"
    );

    let busy = fake(|_, _| {
        done(
            0,
            "{\"daemon\":{\"running\":true,\"answers\":false,\"state\":\"starting_or_ending\",\"pid\":9}}",
        )
    });
    assert_eq!(
        start_task(&busy, &root(), "goal"),
        Start::NotSent(Failure::DaemonBusy)
    );
    assert_eq!(kinds(&busy.seen.borrow()), ["daemon"]);

    let unreadable = fake(|_, _| done(0, "{}"));
    assert_eq!(
        start_task(&unreadable, &root(), "goal"),
        Start::NotSent(Failure::Unreadable)
    );
}

#[test]
fn a_start_runs_the_commands_in_order_and_follows_the_task() {
    let mimlys = fake(happy);
    let Start::Made {
        task,
        follow,
        daemon_replaced,
    } = start_task(&mimlys, &root(), "fix the greeting")
    else {
        panic!("made");
    };
    assert_eq!(daemon_replaced, None);
    let Ok(following) = follow else {
        panic!("followed")
    };
    assert_eq!(following.view.task_id.as_str().len(), 36);
    assert!(following.cursor >= 5);
    assert!(following.view.waiting.waits());
    assert_eq!(
        kinds(&mimlys.seen.borrow()),
        ["daemon", "run", "events", "show", "daemon"],
        "the daemon is read before the writing command and again after it; the cursor comes before the task is read"
    );
    let seen = mimlys.seen.borrow();
    assert_eq!(
        seen[1],
        Invocation::RunDetached {
            root: root(),
            goal: "fix the greeting".into()
        }
    );
    // Every later command names the task that was made.
    for invocation in &seen[2..4] {
        match invocation {
            Invocation::Events { task: t, .. } | Invocation::TaskShow(t) => assert_eq!(t, &task),
            other => panic!("{other:?}"),
        }
    }
}

#[test]
fn a_task_recorded_for_another_folder_is_not_followed() {
    let mimlys = fake(happy);
    let Start::Made { follow, .. } = start_task(&mimlys, "/somewhere/else", "g") else {
        panic!("made");
    };
    assert_eq!(
        follow,
        Err(FollowStop::ScopeMismatch {
            recorded: ROOT.to_owned()
        })
    );
}

#[test]
fn a_new_daemon_pid_after_the_command_is_reported() {
    let mimlys = fake(|invocation, index| match invocation {
        // The first read says pid 100; the one after the command says 200.
        Invocation::DaemonStatus => done(0, &daemon_with_pid(if index == 0 { 100 } else { 200 })),
        other => happy(other, index),
    });
    let Start::Made {
        daemon_replaced, ..
    } = start_task(&mimlys, &root(), "g")
    else {
        panic!()
    };
    assert_eq!(daemon_replaced, Some(200));
}

#[test]
fn a_daemon_that_cannot_be_read_afterwards_says_nothing() {
    let mimlys = fake(|invocation, index| match invocation {
        Invocation::DaemonStatus if index > 0 => done(0, "garbage"),
        other => happy(other, index),
    });
    let Start::Made {
        daemon_replaced, ..
    } = start_task(&mimlys, &root(), "g")
    else {
        panic!()
    };
    assert_eq!(daemon_replaced, None);
}

#[test]
fn a_refusal_from_mimlys_made_no_task() {
    let mimlys = fake(|invocation, index| match invocation {
        Invocation::RunDetached { .. } => done(1, ERROR_STATE),
        other => happy(other, index),
    });
    let Start::Refused(error) = start_task(&mimlys, &root(), "g") else {
        panic!()
    };
    assert_eq!(error.kind, "state");
    assert_eq!(
        kinds(&mimlys.seen.borrow()),
        ["daemon", "run"],
        "nothing is followed"
    );
}

#[test]
fn a_run_that_timed_out_or_cannot_be_read_may_or_may_not_have_made_a_task() {
    for (error, expected) in [
        (
            RunError::TimedOut { seconds: 60 },
            Failure::TimedOut { seconds: 60 },
        ),
        (RunError::Unwaitable, Failure::Unwaitable),
        (RunError::TooLarge, Failure::TooLarge),
    ] {
        let mimlys = fake(move |invocation, index| match invocation {
            Invocation::RunDetached { .. } => Err(error),
            other => happy(other, index),
        });
        assert_eq!(start_task(&mimlys, &root(), "g"), Start::Unknown(expected));
    }
    for text in ["", "not json", "{}", "{\"task\":{\"task_id\":\"bad\"}}"] {
        let mimlys = fake(move |invocation, index| match invocation {
            Invocation::RunDetached { .. } => done(0, text),
            other => happy(other, index),
        });
        assert_eq!(
            start_task(&mimlys, &root(), "g"),
            Start::Unknown(Failure::Unreadable),
            "{text:?}"
        );
    }
    // Exit 1 and no error document at all.
    let mimlys = fake(|invocation, index| match invocation {
        Invocation::RunDetached { .. } => done(1, "oops"),
        other => happy(other, index),
    });
    assert_eq!(
        start_task(&mimlys, &root(), "g"),
        Start::Unknown(Failure::Unreadable)
    );
}

#[test]
fn a_program_that_cannot_start_sent_nothing() {
    let mimlys = fake(|invocation, index| match invocation {
        Invocation::RunDetached { .. } => Err(RunError::CannotRun),
        other => happy(other, index),
    });
    assert_eq!(
        start_task(&mimlys, &root(), "g"),
        Start::NotSent(Failure::CannotRun)
    );
}

#[test]
fn a_task_that_was_made_and_cannot_be_read_is_still_made() {
    let mimlys = fake(|invocation, index| match invocation {
        Invocation::TaskShow(_) => done(0, "{}"),
        other => happy(other, index),
    });
    let Start::Made { task, follow, .. } = start_task(&mimlys, &root(), "g") else {
        panic!()
    };
    assert_eq!(task.as_str().len(), 36);
    assert_eq!(follow, Err(FollowStop::Unreadable(Failure::Unreadable)));
}

#[test]
fn a_poll_with_nothing_new_runs_one_command_and_changes_nothing() {
    let mimlys = fake(|_, _| done(0, EVENTS_NOTHING_NEW));
    let task = MimlysId::parse("01a2bf81-ade0-70ad-b665-72444871d384").unwrap();
    assert_eq!(
        poll(&mimlys, &task, 7).unwrap(),
        Polled {
            cursor: 7,
            view: None
        }
    );
    assert_eq!(kinds(&mimlys.seen.borrow()), ["events-since"]);
    assert_eq!(
        mimlys.seen.borrow()[0],
        Invocation::Events {
            task,
            since: Some(7)
        }
    );
}

#[test]
fn a_poll_with_news_moves_the_cursor_and_reads_the_task() {
    let mimlys = fake(|invocation, _| match invocation {
        Invocation::Events { .. } => done(
            0,
            "[{\"position\": 21, \"record\": {}}, {\"position\": 23, \"record\": {}}]",
        ),
        _ => done(0, TASK_SHOW_APPROVAL),
    });
    let task = MimlysId::parse("01a2bf81-ade0-70ad-b665-72444871d384").unwrap();
    let polled = poll(&mimlys, &task, 7).unwrap();
    assert_eq!(polled.cursor, 23);
    assert!(polled.view.unwrap().waiting.waits());
    assert_eq!(kinds(&mimlys.seen.borrow()), ["events-since", "show"]);
}

#[test]
fn a_poll_that_fails_says_why_and_keeps_nothing() {
    let task = MimlysId::parse("01a2bf81-ade0-70ad-b665-72444871d384").unwrap();
    let timed_out = fake(|_, _| Err(RunError::TimedOut { seconds: 10 }));
    assert_eq!(
        poll(&timed_out, &task, 1),
        Err(Failure::TimedOut { seconds: 10 })
    );
    let garbage = fake(|_, _| done(0, "<html>"));
    assert_eq!(poll(&garbage, &task, 1), Err(Failure::Unreadable));
}

#[test]
fn a_task_show_over_the_cap_is_a_failure_not_a_parse() {
    let task = MimlysId::parse("01a2bf81-ade0-70ad-b665-72444871d384").unwrap();
    let big = fake(|_, _| Err(RunError::TooLarge));
    assert_eq!(read_task(&big, &task), Err(Failure::TooLarge));
}

#[test]
fn the_daemon_reading_is_the_only_status_command_a_start_uses_before_it_writes() {
    // A start never runs `daemon start`: there is no invocation for it at all.
    let mimlys = fake(happy);
    let _ = start_task(&mimlys, &root(), "g");
    for invocation in mimlys.seen.borrow().iter() {
        let args = invocation.args();
        assert!(
            !args.windows(2).any(|w| w == ["daemon", "start"]),
            "{args:?}: Tekstide never starts mimlys's daemon"
        );
    }
    let _ = DAEMON_RUNNING;
}

/// The fixture's task id, and an id of another task.
const FIXTURE_TASK: &str = "01a2bf81-ade0-70ad-b665-72444871d384";
const OTHER_TASK: &str = "01a2bf81-ade0-70ad-b665-72444871d999";

#[test]
fn a_task_show_about_another_task_is_unreadable_and_gives_no_card() {
    // `task show A` answers with B's document: pairing A's id with B's approval id would send a
    // decision about the wrong request, so the answer is refused whole.
    let about_another = fake(|invocation, _| match invocation {
        Invocation::TaskShow(_) => done(0, &TASK_SHOW_APPROVAL.replace(FIXTURE_TASK, OTHER_TASK)),
        _ => done(0, EVENTS),
    });
    let task = MimlysId::parse(FIXTURE_TASK).unwrap();
    assert_eq!(read_task(&about_another, &task), Err(Failure::Unreadable));
    // Following and polling go through the same read.
    assert_eq!(
        begin_following(&about_another, &task, ROOT),
        Err(FollowStop::Unreadable(Failure::Unreadable))
    );
    assert_eq!(poll(&about_another, &task, 1), Err(Failure::Unreadable));
    // And the document of the task that was asked for is read as before.
    let right = fake(happy);
    assert!(read_task(&right, &task).unwrap().waiting.waits());
}

// ---------------------------------------------------------------------------------------------
// Part 2: answering
// ---------------------------------------------------------------------------------------------

const APPROVAL: &str = "01a2bf81-ade0-70ad-b665-72444871d385";

fn answer(mimlys: &dyn Mimlys, decision: Decision, note: Option<&str>) -> Decided {
    send_decision(
        mimlys,
        100,
        &MimlysId::parse(FIXTURE_TASK).unwrap(),
        &MimlysId::parse(APPROVAL).unwrap(),
        decision,
        note.map(|text| Note::optional(text).unwrap().unwrap()),
    )
}

const ERROR_STATE_NO_ID: &str = r#"{"error":{"detail":{},"kind":"state","message":"input approve_action is not valid in state running"}}"#;
const ERROR_INVALID: &str = r#"{"error":{"detail":{},"kind":"invalid_request","message":"invalid request: the note exceeds LIM-D2"}}"#;

#[test]
fn a_decision_that_mimlys_takes_is_applied_and_reads_nothing_more() {
    let mimlys = fake(happy);
    let decided = answer(&mimlys, Decision::Approve, None);
    assert_eq!(decided.sent, Sent::Applied);
    assert_eq!(decided.task, None, "the follow tick reads the card next");
    assert_eq!(decided.daemon_replaced, None);
    // The decision, then the daemon's pid again.
    assert_eq!(kinds(&mimlys.seen.borrow()), ["decide", "daemon"]);
}

#[test]
fn a_state_refusal_in_either_form_is_decided_elsewhere_and_the_task_is_read_again() {
    // Q4 (a new id, `detail.approval_id`) and Q5 (empty detail, another wording).
    for text in [ERROR_STATE, ERROR_STATE_NO_ID] {
        let mimlys = fake(|invocation, _| match invocation {
            Invocation::Decide { .. } => done(1, text),
            other => happy(other, 0),
        });
        let decided = answer(&mimlys, Decision::Reject, None);
        assert_eq!(decided.sent, Sent::DecidedElsewhere, "{text}");
        assert!(
            matches!(decided.task, Some(Ok(_))),
            "task show is read again, to say what the task waits for now"
        );
        assert_eq!(kinds(&mimlys.seen.borrow()), ["decide", "show", "daemon"]);
    }
}

#[test]
fn any_other_refusal_is_mimlys_message_and_nothing_is_read_again() {
    let mimlys = fake(|invocation, _| match invocation {
        Invocation::Decide { .. } => done(1, ERROR_INVALID),
        other => happy(other, 0),
    });
    let decided = answer(&mimlys, Decision::Approve, Some("x"));
    assert_eq!(
        decided.sent,
        Sent::Refused(MimlysError {
            kind: "invalid_request".to_owned(),
            message: "invalid request: the note exceeds LIM-D2".to_owned()
        })
    );
    assert_eq!(decided.task, None);
}

#[test]
fn a_refusal_is_a_refusal_whatever_the_exit_code() {
    let mimlys = fake(|invocation, _| match invocation {
        Invocation::Decide { .. } => done(0, ERROR_STATE_NO_ID),
        other => happy(other, 0),
    });
    assert_eq!(
        answer(&mimlys, Decision::Approve, None).sent,
        Sent::DecidedElsewhere
    );
}

#[test]
fn a_deadline_an_unreadable_answer_and_a_failed_wait_are_unknown_and_the_task_is_read_again() {
    for run in [
        Err(RunError::TimedOut { seconds: 10 }),
        Err(RunError::Unwaitable),
        Err(RunError::TooLarge),
        done(0, "not json"),
        done(1, "{}"),
        done(0, ""),
    ] {
        let run = std::cell::RefCell::new(Some(run));
        let mimlys = fake(|invocation, _| match invocation {
            Invocation::Decide { .. } => run.borrow_mut().take().unwrap(),
            other => happy(other, 0),
        });
        let decided = answer(&mimlys, Decision::Approve, None);
        assert!(
            matches!(decided.sent, Sent::Unknown(_)),
            "{:?}",
            decided.sent
        );
        assert!(decided.task.is_some(), "the task is read again");
    }
}

#[test]
fn a_program_that_cannot_start_sent_nothing_and_reads_nothing() {
    let mimlys = fake(|invocation, _| match invocation {
        Invocation::Decide { .. } => Err(RunError::CannotRun),
        other => happy(other, 0),
    });
    let decided = answer(&mimlys, Decision::Approve, None);
    assert_eq!(decided.sent, Sent::NotRun);
    assert_eq!(decided.task, None);
    assert_eq!(kinds(&mimlys.seen.borrow()), ["decide"]);
}

#[test]
fn a_daemon_started_in_between_is_said_after_a_decision_too() {
    let mimlys = fake(|invocation, _| match invocation {
        Invocation::DaemonStatus => done(0, &daemon_with_pid(222)),
        other => happy(other, 0),
    });
    let decided = answer(&mimlys, Decision::Approve, None);
    assert_eq!(decided.sent, Sent::Applied);
    assert_eq!(decided.daemon_replaced, Some(222));
}

#[test]
fn the_decision_carries_the_ids_and_the_note_it_was_given() {
    let mimlys = fake(happy);
    let _ = answer(&mimlys, Decision::RejectAndHalt, Some("--halt"));
    let seen = mimlys.seen.borrow();
    let Invocation::Decide {
        task,
        approval,
        decision,
        note,
    } = &seen[0]
    else {
        panic!("the first command is the decision: {seen:?}");
    };
    assert_eq!(task.as_str(), FIXTURE_TASK);
    assert_eq!(approval.as_str(), APPROVAL);
    assert_eq!(*decision, Decision::RejectAndHalt);
    assert_eq!(note.as_ref().unwrap().as_str(), "--halt");
}
