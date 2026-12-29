use serde_json::{Value, json};

use super::*;

// Real answers of mimlys 0.16.0 from its checked archive on the fake backend, in a throwaway store
// (`gen-fixtures.sh`): the parser is tested against what mimlys prints, not against what the
// documentation says it prints.
const DAEMON_NOT_RUNNING: &str = include_str!("../fixtures/daemon-status-not-running.json");
const DAEMON_RUNNING: &str = include_str!("../fixtures/daemon-status-running.json");
const STATUS: &str = include_str!("../fixtures/status.json");
const RUN_DETACH: &str = include_str!("../fixtures/run-detach.json");
const TASK_SHOW_APPROVAL: &str = include_str!("../fixtures/task-show-approval.json");
const TASK_SHOW_PLAN: &str = include_str!("../fixtures/task-show-plan.json");
const EVENTS: &str = include_str!("../fixtures/events.json");
const EVENTS_NOTHING_NEW: &str = include_str!("../fixtures/events-nothing-new.json");
const ERROR_STATE: &str = include_str!("../fixtures/error-state.json");

fn parse(text: &str) -> Value {
    parse_json(text.as_bytes()).expect("a fixture is JSON")
}

#[test]
fn the_daemon_status_of_each_state() {
    assert_eq!(
        daemon_state(&parse(DAEMON_NOT_RUNNING)),
        Ok(DaemonState::NotRunning)
    );
    assert!(matches!(
        daemon_state(&parse(DAEMON_RUNNING)),
        Ok(DaemonState::Running { pid }) if pid > 0
    ));
    // 0.15's documented form of a daemon that holds the store and does not answer.
    let busy = json!({"daemon": {"running": true, "answers": false, "state": "starting_or_ending",
        "pid": 4242, "log": "/x", "log_tail": null}});
    assert_eq!(daemon_state(&busy), Ok(DaemonState::Busy { pid: 4242 }));
    let answering = json!({"daemon": {"running": true, "answers": true, "pid": 7}});
    assert_eq!(
        daemon_state(&answering),
        Ok(DaemonState::Running { pid: 7 })
    );
}

#[test]
fn a_daemon_status_that_is_not_readable_is_unreadable() {
    for bad in [
        json!({}),
        json!({"daemon": {}}),
        json!({"daemon": {"running": "yes"}}),
        json!({"daemon": {"running": true}}),
        json!({"daemon": {"running": true, "pid": "7"}}),
        json!({"daemon": {"running": true, "pid": -1}}),
        json!({"daemon": {"running": true, "pid": 7, "answers": "no"}}),
        json!([]),
    ] {
        assert_eq!(daemon_state(&bad), Err(Unreadable), "{bad}");
    }
}

#[test]
fn the_tier_is_read_as_written() {
    assert_eq!(status_tier(&parse(STATUS)), Ok("full".to_owned()));
    assert_eq!(status_tier(&json!({"tier": "core"})), Ok("core".to_owned()));
    assert_eq!(status_tier(&json!({"tier": 3})), Err(Unreadable));
    assert_eq!(status_tier(&json!({})), Err(Unreadable));
}

#[test]
fn a_run_answer_gives_the_task_id_and_checks_its_shape() {
    let id = run_task_id(&parse(RUN_DETACH)).unwrap();
    assert_eq!(id.as_str().len(), 36);
    for bad in [
        json!({"task": {"task_id": "--approval=x"}}),
        json!({"task": {"task_id": 5}}),
        json!({"task": {}}),
        json!({}),
    ] {
        assert_eq!(run_task_id(&bad), Err(Unreadable), "{bad}");
    }
}

#[test]
fn a_task_that_waits_for_approval_gives_the_card_in_full() {
    let view = task_view(&parse(TASK_SHOW_APPROVAL)).unwrap();
    assert_eq!(
        view.state,
        Word {
            word: "waiting_user".into(),
            known: true
        }
    );
    assert!(view.scope_root.ends_with("/proj"), "{}", view.scope_root);
    assert_eq!(view.goal, "fix the greeting");
    let Waiting::Approval(Some(card)) = &view.waiting else {
        panic!("a card: {:?}", view.waiting);
    };
    assert_eq!(card.approval_id.as_str().len(), 36);
    let labels: Vec<&str> = card.rendered.iter().map(|l| l.label.as_str()).collect();
    assert_eq!(labels[0], "Tool");
    assert!(
        labels.contains(&"Effect") && labels.contains(&"Arguments"),
        "{labels:?}"
    );
    let names: Vec<&str> = card.arguments.iter().map(|a| a.name.as_str()).collect();
    assert_eq!(names, ["path", "content"]);
    assert!(
        card.arguments[0]
            .resolved
            .as_deref()
            .unwrap()
            .contains("greeting.txt")
    );
    assert_eq!(card.arguments[1].resolved, None);
    // The real model_reason keeps the LF and the TAB mimlys left in it (review 770's Q7): kept raw.
    assert_eq!(
        card.model_reason.as_deref(),
        Some("fix the spelling\nsecond line of the reason\ttab")
    );
    assert!(view.waiting.waits());
}

#[test]
fn a_task_that_waits_for_a_plan_has_no_card_and_a_plan() {
    let view = task_view(&parse(TASK_SHOW_PLAN)).unwrap();
    let Waiting::Plan(Some(plan)) = &view.waiting else {
        panic!("a plan: {:?}", view.waiting);
    };
    assert_eq!(plan.version, 1);
    assert_eq!(plan.steps, ["read the file", "fix the spelling"]);
    assert!(
        view.waiting.waits(),
        "a plan is never shown as nothing to answer"
    );
}

fn task_doc(extra: Value) -> Value {
    let mut base = json!({
        "task": {"task_id": "01a2b756-5613-7636-8968-716bcfddc544", "goal": "g",
                 "state": "running", "scope": {"root": "/p", "include": []}},
        "pending_approval": null, "pending_question": null, "plan": null
    });
    for (key, value) in extra.as_object().unwrap() {
        match key.as_str() {
            "state" | "wait_kind" | "goal" | "scope" => {
                base["task"][key] = value.clone();
            }
            _ => base[key] = value.clone(),
        }
    }
    base
}

#[test]
fn a_task_that_does_not_wait_waits_for_nothing() {
    for state in [
        "created",
        "running",
        "paused",
        "halted",
        "recovering",
        "completed",
        "failed",
        "cancelled",
    ] {
        let view = task_view(&task_doc(json!({"state": state}))).unwrap();
        assert_eq!(view.waiting, Waiting::Nothing, "{state}");
        assert!(view.state.known);
    }
    assert!(
        task_view(&task_doc(json!({"state": "completed"})))
            .unwrap()
            .state
            .is_terminal()
    );
    assert!(
        task_view(&task_doc(json!({"state": "failed"})))
            .unwrap()
            .state
            .is_terminal()
    );
    assert!(
        task_view(&task_doc(json!({"state": "cancelled"})))
            .unwrap()
            .state
            .is_terminal()
    );
    // halted and paused are still followed: mimlys's own commands can set them running again.
    assert!(
        !task_view(&task_doc(json!({"state": "halted"})))
            .unwrap()
            .state
            .is_terminal()
    );
    assert!(
        !task_view(&task_doc(json!({"state": "paused"})))
            .unwrap()
            .state
            .is_terminal()
    );
}

#[test]
fn an_unknown_state_word_and_an_unknown_wait_kind_are_kept_as_written() {
    let view = task_view(&task_doc(json!({"state": "levitating"}))).unwrap();
    assert_eq!(
        view.state,
        Word {
            word: "levitating".into(),
            known: false
        }
    );
    assert!(!view.state.is_terminal());

    let view = task_view(&task_doc(
        json!({"state": "waiting_user", "wait_kind": "telepathy"}),
    ))
    .unwrap();
    assert_eq!(view.waiting, Waiting::Unknown("telepathy".into()));
    assert!(
        view.waiting.waits(),
        "never shown as having nothing to answer"
    );
}

#[test]
fn a_waiting_task_whose_card_is_not_there_yet_has_none() {
    // Events lag the store: the state says approval, the request is not pending in this read.
    let view = task_view(&task_doc(
        json!({"state": "waiting_user", "wait_kind": "approval"}),
    ))
    .unwrap();
    assert_eq!(view.waiting, Waiting::Approval(None));
    let decided = task_doc(json!({"state": "waiting_user", "wait_kind": "approval",
        "pending_approval": {"status": "approved"}}));
    assert_eq!(
        task_view(&decided).unwrap().waiting,
        Waiting::Approval(None)
    );
}

#[test]
fn a_question_gives_its_text() {
    let view = task_view(&task_doc(
        json!({"state": "waiting_user", "wait_kind": "question",
        "pending_question": {"question_id": "q", "text": "which file?\nthe big one?"}}),
    ))
    .unwrap();
    assert_eq!(
        view.waiting,
        Waiting::Question(Some(Question {
            text: "which file?\nthe big one?".into()
        }))
    );
}

#[test]
fn a_missing_field_or_one_of_the_wrong_type_makes_the_whole_task_unreadable() {
    let card = |change: &dyn Fn(&mut Value)| {
        let mut doc = parse(TASK_SHOW_APPROVAL);
        change(&mut doc);
        task_view(&doc)
    };
    assert!(card(&|_| {}).is_ok());
    assert_eq!(
        card(&|d| {
            d["task"].as_object_mut().unwrap().remove("goal");
        }),
        Err(Unreadable)
    );
    assert_eq!(card(&|d| d["task"]["goal"] = json!(7)), Err(Unreadable));
    assert_eq!(card(&|d| d["task"]["state"] = json!(null)), Err(Unreadable));
    assert_eq!(
        card(&|d| {
            d["task"].as_object_mut().unwrap().remove("scope");
        }),
        Err(Unreadable)
    );
    assert_eq!(
        card(&|d| d["task"]["scope"]["root"] = json!(1)),
        Err(Unreadable)
    );
    assert_eq!(
        card(&|d| {
            d["task"].as_object_mut().unwrap().remove("wait_kind");
        }),
        Err(Unreadable)
    );
    assert_eq!(
        card(&|d| d["task"]["task_id"] = json!("not-an-id")),
        Err(Unreadable)
    );
    assert_eq!(
        card(&|d| d["pending_approval"]["approval_id"] = json!("x")),
        Err(Unreadable)
    );
    assert_eq!(
        card(&|d| d["pending_approval"]["arguments"] = json!(null)),
        Err(Unreadable)
    );
    assert_eq!(
        card(&|d| d["pending_approval"]["arguments"][0]["value"] = json!(5)),
        Err(Unreadable)
    );
    assert_eq!(
        card(&|d| d["pending_approval"]["arguments"][0]["resolved"] = json!(5)),
        Err(Unreadable)
    );
    assert_eq!(
        card(&|d| d["pending_approval"]["rendered"] = json!({})),
        Err(Unreadable)
    );
    assert_eq!(
        card(&|d| d["pending_approval"]["rendered"]["lines"][0]["label"] = json!(1)),
        Err(Unreadable)
    );
    assert_eq!(
        card(&|d| d["pending_approval"]["model_reason"] = json!(4)),
        Err(Unreadable)
    );
    assert_eq!(
        card(&|d| {
            d["pending_approval"]
                .as_object_mut()
                .unwrap()
                .remove("model_reason");
        }),
        Err(Unreadable)
    );
    assert_eq!(
        card(&|d| d["pending_approval"] = json!("a string")),
        Err(Unreadable)
    );
    assert_eq!(
        card(&|d| {
            d.as_object_mut().unwrap().remove("pending_approval");
        }),
        Err(Unreadable)
    );
    // A null reason is none, not unreadable.
    let none = card(&|d| d["pending_approval"]["model_reason"] = json!(null)).unwrap();
    assert!(matches!(
        none.waiting,
        Waiting::Approval(Some(ApprovalCard {
            model_reason: None,
            ..
        }))
    ));
    // A field Tekstide does not read is ignored.
    assert!(card(&|d| d["something_new"] = json!({"a": [1, 2]})).is_ok());
}

#[test]
fn a_plan_with_a_step_that_is_not_text_is_unreadable() {
    let mut doc = parse(TASK_SHOW_PLAN);
    doc["plan"]["steps"][0] = json!(1);
    assert_eq!(task_view(&doc), Err(Unreadable));
    let mut doc = parse(TASK_SHOW_PLAN);
    doc["plan"]["version"] = json!("1");
    assert_eq!(task_view(&doc), Err(Unreadable));
}

#[test]
fn an_argument_of_a_hundred_thousand_characters_is_kept_in_full() {
    let mut doc = parse(TASK_SHOW_APPROVAL);
    let long = "x".repeat(100_000);
    doc["pending_approval"]["arguments"][1]["value"] = json!(long);
    let view = task_view(&doc).unwrap();
    let Waiting::Approval(Some(card)) = view.waiting else {
        panic!()
    };
    assert_eq!(card.arguments[1].value.len(), 100_000);
}

#[test]
fn events_give_the_highest_position_and_an_empty_answer_means_nothing_changed() {
    let highest = highest_event_position(&parse(EVENTS)).unwrap().unwrap();
    assert!(highest >= 5, "{highest}");
    assert_eq!(highest_event_position(&parse(EVENTS_NOTHING_NEW)), Ok(None));
    // Out of order is still the highest.
    assert_eq!(
        highest_event_position(&json!([{"position": 9}, {"position": 3}, {"position": 12}])),
        Ok(Some(12))
    );
    for bad in [
        json!({}),
        json!([{"nope": 1}]),
        json!([{"position": "1"}]),
        json!([{"position": -1}]),
        json!(null),
    ] {
        assert_eq!(highest_event_position(&bad), Err(Unreadable), "{bad}");
    }
}

#[test]
fn an_error_document_is_read_with_its_kind_and_message() {
    let error = error_document(&parse(ERROR_STATE)).unwrap();
    assert_eq!(error.kind, "state");
    assert!(error.message.contains("nothing was decided"));
    assert_eq!(error_document(&parse(RUN_DETACH)), None);
    assert_eq!(
        error_document(&json!({"error": {"kind": 1, "message": "m"}})),
        None
    );
    assert_eq!(error_document(&json!({"error": {"kind": "k"}})), None);
}

#[test]
fn bytes_that_are_not_json_are_unreadable() {
    assert_eq!(parse_json(b""), Err(Unreadable));
    assert_eq!(parse_json(b"not json"), Err(Unreadable));
    assert_eq!(parse_json(&[0xff, 0xfe]), Err(Unreadable));
    assert_eq!(parse_json(b"{\"a\":"), Err(Unreadable));
}
