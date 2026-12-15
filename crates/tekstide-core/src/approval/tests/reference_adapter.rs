//! RFC-022 PR-022-B: the reference adapter's own review gate.
//!
//! Every test here spawns the *compiled* `reference_adapter` binary
//! (`src/bin/reference_adapter.rs`) as a real child process and drives it
//! against the real, unmodified `ApprovalChannelEndpoint` and
//! `ApprovalCoordinator` -- never a mock, never a reimplementation of
//! either side's own logic. `reference_adapter_binary_path()` locates
//! that exact compiled artifact (see its own doc comment for why this is
//! not simply `env!("CARGO_BIN_EXE_reference_adapter")`).

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::agent::VerifiedCwd;
use crate::approval::{
    APPROVAL_SOCKET_PATH_ENV_VAR, APPROVAL_TOKEN_ENV_VAR, ApprovalChannelDirectory,
    ApprovalChannelEndpoint, ApprovalChannelErrorReason, ApprovalChannelPathRequest,
    ApprovalChannelPathResolver, ApprovalCoordinator, ApprovalQueueLimits, DecideOutcome,
    ReceiveOutcome, SimpleDecision,
};
use crate::audit::{
    AuditCoordinator, AuditHealth, AuditPathRequest, AuditPathResolver, AuditStore,
};
use crate::domain::AgentRunId;
use crate::project::ProjectId;
use crate::test_support::{KillOnDropChild, RealProcessLimiter};

const PROJECT_ROOT: &str = "/home/user/project";
/// Short by design -- see `unique_temp_dir`'s doc comment.
const STATE_ROOT_LABEL_PREFIX: &str = "ta";

/// A real, sqlite-backed `AuditStore` -- mirrors `coordinator.rs`'s own
/// `TestAudit` (that one is private to a sibling test file, so this is a
/// duplicate rather than a reuse; both construct the same real, public
/// path production code uses).
struct TestAudit {
    store: AuditStore,
    health: AuditHealth,
}

impl TestAudit {
    fn new(name: &str) -> Self {
        let state_root = unique_temp_dir(&format!("audit-{name}"));
        std::fs::create_dir_all(&state_root).expect("create temp audit state root");
        crate::test_support::remove_when_this_test_ends(state_root.clone());
        let state_root = state_root
            .canonicalize()
            .expect("canonicalize temp audit state root");
        let storage_path = AuditPathResolver
            .resolve(AuditPathRequest::new(state_root, Vec::new()))
            .expect("resolve audit storage path");
        let store = AuditStore::open(storage_path).expect("open a real audit store");
        Self {
            store,
            health: AuditHealth::default(),
        }
    }

    fn coordinator(&mut self) -> AuditCoordinator<'_> {
        AuditCoordinator::new(&mut self.store, &mut self.health)
    }
}

/// Deliberately short: a Unix `sun_path` is bounded (~107 usable bytes,
/// `ApprovalChannelEndpoint::bind`'s own `max_socket_path_len`), and the
/// full socket path is `<this>/approval/<agent-run-id>.sock` --
/// `AgentRunId::for_test`'s own format (`agent-run-` plus 12 hex digits)
/// already spends 22 of that budget before this directory name is even
/// considered. A timestamp-plus-nanoseconds label (tried first) blew the
/// budget outright; pid-plus-counter is unique enough for one test binary
/// run and comfortably shorter.
fn unique_temp_dir(label: &str) -> PathBuf {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let sequence = COUNTER.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!(
        "{STATE_ROOT_LABEL_PREFIX}-{label}-{}-{sequence}",
        std::process::id()
    ))
}

struct TestChannel {
    directory: ApprovalChannelDirectory,
    base: PathBuf,
}

impl TestChannel {
    fn new(label: &str) -> Self {
        let base = unique_temp_dir(label);
        std::fs::create_dir_all(&base).expect("create temp channel state root");
        let directory = ApprovalChannelPathResolver
            .resolve(ApprovalChannelPathRequest::new(base.clone(), Vec::new()))
            .expect("resolve approval channel directory");
        Self { directory, base }
    }

    fn bind(&self, agent_run_id: &AgentRunId) -> (ApprovalChannelEndpoint, String, PathBuf) {
        let (endpoint, raw_token) = ApprovalChannelEndpoint::bind(&self.directory, agent_run_id)
            .expect("bind a real approval channel endpoint");
        let socket_path = self.directory.socket_path(agent_run_id);
        (endpoint, raw_token, socket_path)
    }
}

impl Drop for TestChannel {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.base);
    }
}

/// One shared rule now, not six independently-maintained copies --
/// `test_support::spawned_helper_binary_path` (review's own helper-
/// binary-path brief).
fn reference_adapter_binary_path() -> PathBuf {
    crate::test_support::spawned_helper_binary_path("reference_adapter")
}

/// Spawns the real compiled adapter binary. `token`/`socket_path`:
/// `None` omits the corresponding env var entirely (the missing-token
/// and missing-socket-path cases); `Some` sets it to exactly that value,
/// whether or not it is the real one (the wrong-token case reuses this
/// same helper). Both travel through the environment, matching PR-022-C's
/// production spawn path exactly -- this binary takes neither as a CLI
/// argument, so a test spawning it directly and the production
/// `spawn_adapter` (`runtime::terminal::launch`) exercise the identical
/// contract.
/// `test-process-leak.md`: returns [`KillOnDropChild`], not a bare
/// `std::process::Child` -- every real adapter process this module spawns
/// must be killed and reaped if a test panics before its own cleanup runs.
fn spawn_adapter(
    socket_path: Option<&PathBuf>,
    token: Option<&str>,
    argv: &[&str],
) -> KillOnDropChild {
    let mut command = Command::new(reference_adapter_binary_path());
    command
        .args(argv)
        .env_clear()
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(token) = token {
        command.env(APPROVAL_TOKEN_ENV_VAR, token);
    }
    if let Some(socket_path) = socket_path {
        command.env(APPROVAL_SOCKET_PATH_ENV_VAR, socket_path);
    }
    KillOnDropChild::new(
        command
            .spawn()
            .expect("reference_adapter binary should spawn"),
    )
}

fn finish(child: KillOnDropChild) -> Output {
    child
        .wait_with_output()
        .expect("reference_adapter binary should exit")
}

fn stdout_text(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

/// The full happy path: a real spawned adapter process, a real accepted
/// connection, a real coordinator classifying and deciding, and the
/// decision travelling back over the same real socket to a process that
/// is not this test -- proven by exit code and by what the adapter itself
/// printed after parsing the decision it received, not by inspecting
/// anything on the server side alone.
#[test]
fn a_real_adapter_process_completes_a_full_approve_round_trip() {
    let _real_process_slot = RealProcessLimiter::acquire();
    let channel = TestChannel::new("approve");
    let agent_run_id = AgentRunId::for_test(1);
    let (endpoint, raw_token, socket_path) = channel.bind(&agent_run_id);

    let child = spawn_adapter(Some(&socket_path), Some(&raw_token), &["git", "status"]);

    let accepted = endpoint
        .accept_proposal()
        .expect("the real adapter's proposal should authenticate and parse");

    let mut coordinator = ApprovalCoordinator::new();
    let mut audit = TestAudit::new("approve");
    let proposal_id = accepted.proposal.proposal_id().clone();
    let outcome = coordinator.receive_proposal(
        ProjectId::for_test(1),
        agent_run_id.clone(),
        &VerifiedCwd::for_test(PROJECT_ROOT),
        std::path::Path::new(PROJECT_ROOT),
        channel.directory.state_root(),
        accepted,
        ApprovalQueueLimits::default(),
        &mut audit.coordinator(),
    );
    assert!(
        matches!(outcome, ReceiveOutcome::Created { .. }),
        "a first-time proposal from a real adapter should be accepted as Created: {outcome:?}"
    );

    let decide_outcome = coordinator.decide(
        &agent_run_id,
        &proposal_id,
        SimpleDecision::ApprovedOnce,
        &mut audit.coordinator(),
    );
    let DecideOutcome::Decided { sent, .. } = decide_outcome else {
        panic!("deciding a freshly-created proposal should reach Decided: {decide_outcome:?}");
    };
    sent.expect("sending the decision back over the real connection should succeed");

    let output = finish(child);
    assert_eq!(
        output.status.code(),
        Some(0),
        "an approved_once decision should exit 0; stdout: {}, stderr: {}",
        stdout_text(&output),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        stdout_text(&output).contains("approved_once"),
        "the adapter should report the decision it actually received: {}",
        stdout_text(&output)
    );
}

/// The other half of "both decisions exercised" -- covering only approve
/// proves the easier one. Same real round trip, `SimpleDecision::Rejected`
/// this time.
#[test]
fn a_real_adapter_process_completes_a_full_reject_round_trip() {
    let _real_process_slot = RealProcessLimiter::acquire();
    let channel = TestChannel::new("reject");
    let agent_run_id = AgentRunId::for_test(2);
    let (endpoint, raw_token, socket_path) = channel.bind(&agent_run_id);

    let child = spawn_adapter(
        Some(&socket_path),
        Some(&raw_token),
        &["rm", "-rf", "/nonexistent"],
    );

    let accepted = endpoint
        .accept_proposal()
        .expect("the real adapter's proposal should authenticate and parse");

    let mut coordinator = ApprovalCoordinator::new();
    let mut audit = TestAudit::new("reject");
    let proposal_id = accepted.proposal.proposal_id().clone();
    coordinator.receive_proposal(
        ProjectId::for_test(1),
        agent_run_id.clone(),
        &VerifiedCwd::for_test(PROJECT_ROOT),
        std::path::Path::new(PROJECT_ROOT),
        channel.directory.state_root(),
        accepted,
        ApprovalQueueLimits::default(),
        &mut audit.coordinator(),
    );

    let decide_outcome = coordinator.decide(
        &agent_run_id,
        &proposal_id,
        SimpleDecision::Rejected,
        &mut audit.coordinator(),
    );
    let DecideOutcome::Decided { sent, .. } = decide_outcome else {
        panic!("deciding a freshly-created proposal should reach Decided: {decide_outcome:?}");
    };
    sent.expect("sending the decision back over the real connection should succeed");

    let output = finish(child);
    assert_eq!(
        output.status.code(),
        Some(1),
        "a rejected decision should exit 1; stdout: {}, stderr: {}",
        stdout_text(&output),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        stdout_text(&output).contains("rejected"),
        "the adapter should report the decision it actually received: {}",
        stdout_text(&output)
    );
}

/// "Behaviour on a missing ... token is defined and tested" -- the
/// adapter must refuse to propose at all rather than connecting without
/// one and letting the socket decide what happens.
#[test]
fn a_real_adapter_process_refuses_to_run_without_a_token() {
    let _real_process_slot = RealProcessLimiter::acquire();
    let channel = TestChannel::new("missing-token");
    let agent_run_id = AgentRunId::for_test(3);
    let (_endpoint, _raw_token, socket_path) = channel.bind(&agent_run_id);

    let child = spawn_adapter(Some(&socket_path), None, &["echo", "hi"]);
    let output = finish(child);

    assert_eq!(
        output.status.code(),
        Some(2),
        "a missing TEKSTIDE_APPROVAL_TOKEN must exit with the defined missing-token code, not \
         hang or attempt to connect; stdout: {}, stderr: {}",
        stdout_text(&output),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        String::from_utf8_lossy(&output.stderr).contains(APPROVAL_TOKEN_ENV_VAR),
        "the failure message should name the missing variable, not just fail silently"
    );
}

/// The same treatment for the other required variable, added when
/// PR-022-C moved the socket path from a CLI argument to
/// `APPROVAL_SOCKET_PATH_ENV_VAR`: a missing value must be a defined,
/// immediate refusal, not an attempt to connect to nothing.
#[test]
fn a_real_adapter_process_refuses_to_run_without_a_socket_path() {
    let _real_process_slot = RealProcessLimiter::acquire();
    let child = spawn_adapter(None, Some(&"t".repeat(64)), &["echo", "hi"]);
    let output = finish(child);

    assert_eq!(
        output.status.code(),
        Some(5),
        "a missing TEKSTIDE_APPROVAL_SOCKET_PATH must exit with the defined \
         missing-socket-path code, not hang or attempt to connect; stdout: {}, stderr: {}",
        stdout_text(&output),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        String::from_utf8_lossy(&output.stderr).contains(APPROVAL_SOCKET_PATH_ENV_VAR),
        "the failure message should name the missing variable, not just fail silently"
    );
}

/// "Behaviour on a ... wrong token is defined and tested." The server
/// rejects a bad token by silently dropping the connection (fail-closed
/// without a dialog, per `approval::channel`'s own design) -- so the
/// adapter cannot distinguish this from any other connection failure, and
/// must not hang waiting for a reply that will never come.
#[test]
fn a_real_adapter_process_exits_distinctly_on_a_rejected_token() {
    let _real_process_slot = RealProcessLimiter::acquire();
    let channel = TestChannel::new("wrong-token");
    let agent_run_id = AgentRunId::for_test(4);
    let (endpoint, _raw_token, socket_path) = channel.bind(&agent_run_id);

    let child = spawn_adapter(Some(&socket_path), Some(&"w".repeat(64)), &["echo", "hi"]);

    let server_result = endpoint.accept_proposal();
    assert_eq!(
        server_result.err().map(|error| error.reason),
        Some(ApprovalChannelErrorReason::TokenMismatch),
        "the server side should independently observe the wrong token as a real rejection, \
         not a fluke of the client's own behaviour"
    );

    let output = finish(child);
    assert_eq!(
        output.status.code(),
        Some(3),
        "a rejected token must surface as the defined protocol-failure exit code, not a hang \
         or a panic; stdout: {}, stderr: {}",
        stdout_text(&output),
        String::from_utf8_lossy(&output.stderr)
    );
}

/// **RFC-022 PR-022-E ("the arrival model"): "a decision that can no
/// longer be delivered is not recorded as if it were."** The adapter
/// process is killed for real (`SIGKILL`, then reaped) after it has sent
/// its proposal but before any decision is made -- a genuinely exited
/// process, not a synthesised closed socket, matching the gate's own
/// requirement ("prove it against a real adapter that has actually
/// exited"). No 30-second wait for the adapter's own read timeout is
/// needed: killing the process is itself a real exit, and the kernel
/// tears down its end of the socket as part of that, independent of
/// whether the adapter's own timeout would eventually have fired too.
///
/// `decide` must refuse to authorize or record anything: `Undeliverable`,
/// the request still `Pending`, and no `CommandApprove` audit record at
/// any outcome (`Requested` from `receive_proposal` is the only record
/// that should exist).
#[test]
fn deciding_a_proposal_whose_real_adapter_process_has_already_exited_is_undeliverable() {
    let _real_process_slot = RealProcessLimiter::acquire();
    let channel = TestChannel::new("undeliverable");
    // A real UUID-shaped id, not `AgentRunId::for_test` -- this test
    // queries a real store afterward, and `from_persisted` (the decode
    // path every query row goes through) requires the genuine
    // `<prefix>-<uuid>` shape `for_test`'s short, sequence-based ids do
    // not have (same reason `coordinator.rs`'s own
    // `receive_and_approve_persist_the_expected_audit_records` uses it).
    let agent_run_id = AgentRunId::new_uuid();
    let (endpoint, raw_token, socket_path) = channel.bind(&agent_run_id);

    let mut child = spawn_adapter(Some(&socket_path), Some(&raw_token), &["rm", "-rf", "/"]);

    let accepted = endpoint
        .accept_proposal()
        .expect("the real adapter's proposal should authenticate and parse");

    // The real process exits here -- not a dropped `UnixStream`, not a
    // half-close simulated from this test's own side.
    child.kill().expect("kill the real adapter process");
    child.wait().expect("reap the killed adapter process");

    let mut coordinator = ApprovalCoordinator::new();
    let mut audit = TestAudit::new("undeliverable");
    let proposal_id = accepted.proposal.proposal_id().clone();
    let receive_outcome = coordinator.receive_proposal(
        ProjectId::for_test(1),
        agent_run_id.clone(),
        &VerifiedCwd::for_test(PROJECT_ROOT),
        std::path::Path::new(PROJECT_ROOT),
        channel.directory.state_root(),
        accepted,
        ApprovalQueueLimits::default(),
        &mut audit.coordinator(),
    );
    assert!(
        matches!(receive_outcome, ReceiveOutcome::Created { .. }),
        "the proposal itself was received before the process exited, and must still be: {receive_outcome:?}"
    );

    let decide_outcome = coordinator.decide(
        &agent_run_id,
        &proposal_id,
        SimpleDecision::ApprovedOnce,
        &mut audit.coordinator(),
    );
    assert!(
        matches!(decide_outcome, DecideOutcome::Undeliverable),
        "deciding a proposal whose real adapter has already exited must refuse, not \
         authorize-then-fail-to-send: {decide_outcome:?}"
    );

    let stored = coordinator
        .find(&agent_run_id, &proposal_id)
        .expect("the request must still exist");
    assert_eq!(
        stored.decision,
        crate::domain::ApprovalDecision::Pending,
        "nobody decided -- recording anything else would be false"
    );

    let records = audit
        .store
        .query(&crate::audit::AuditQuery::latest(10))
        .expect("query the real audit store")
        .records
        .into_iter()
        .map(|sequenced| sequenced.record)
        .collect::<Vec<_>>();
    assert!(
        records
            .iter()
            .all(|record| record.action_kind != crate::audit::AuditActionKind::CommandApprove),
        "no CommandApprove record of any outcome may exist for an undeliverable decision -- \
         got: {records:?}"
    );
}

/// Response 229's suggestion: pins the property
/// `a_genuinely_destructive_real_proposal_is_classified_and_promoted_end_to_end`
/// (`crates/tekstide/src/shell/tests.rs`) depends on for its own safety --
/// that this binary only ever *proposes* the argv it is given, never
/// *runs* it. That test hardcodes a real `rm -rf` argv into a wrapper
/// script and trusts nothing here executes it; this is what makes that
/// trust checkable by name rather than by inspection each time. Same
/// source-scan-for-absence shape `crates/tekstide/src/shell/tests.rs`
/// already uses for `no_raw_color_construction_anywhere_in_the_crate`.
///
/// Scans for the concrete Rust APIs that would actually execute a
/// process (`std::process::Command`, the `exec`/`execvp`/`posix_spawn`
/// libc family, `fork`) rather than a broader lexical net -- narrow
/// enough that this test does not fail on unrelated future code (a
/// string that happens to contain "exec", say), wide enough to catch
/// every ordinary way this file could gain a real spawn path.
///
/// **Response 230: this is a denylist, not proof of absence, and that
/// limit is worth stating rather than leaving implicit** -- the same
/// discipline response 203 required for `.advance(`'s own scan. It
/// names the spawn APIs a reviewer could think of; it cannot prove this
/// file never spawns anything, only that it does not use *these*
/// APIs. A `#[no_mangle]` FFI trick, an `unsafe` raw syscall built by
/// hand, or any future process-spawning API not on this list would pass
/// silently. Proportionate to what a reference/demo binary in this
/// codebase would plausibly grow toward, not to an adversarial rewrite
/// of it -- but a reader relying on this test for more than that should
/// know where its coverage actually ends.
#[test]
fn reference_adapter_binary_never_executes_the_argv_it_proposes() {
    let source_path = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/bin/reference_adapter.rs");
    let source = std::fs::read_to_string(&source_path)
        .expect("reference_adapter.rs must be readable from tekstide-core's own crate root");

    for forbidden in [
        "std::process::Command",
        "Command::new",
        "process::Command",
        ".exec(",
        "execvp",
        "execv(",
        "execve",
        "execl",
        "posix_spawn",
        "libc::fork",
    ] {
        assert!(
            !source.contains(forbidden),
            "reference_adapter.rs must never execute the argv it proposes -- found a process-\
             spawning call site (`{forbidden}`) that a real GUI test \
             (a_genuinely_destructive_real_proposal_is_classified_and_promoted_end_to_end) \
             trusts does not exist, since it hardcodes a real `rm -rf` argv on the assumption \
             nothing here runs it"
        );
    }
}

/// Runs the real adapter against a stand-in server that reads its proposal and
/// answers with `frame` exactly as given: the real channel never states a
/// length over its own limit, so it cannot be used to send one.
fn run_against_a_server_answering(label: &str, frame: Vec<u8>) -> Output {
    use std::io::{Read, Write};

    let base = unique_temp_dir(label);
    std::fs::create_dir_all(&base).expect("create temp socket dir");
    let socket_path = base.join("s");
    let listener = std::os::unix::net::UnixListener::bind(&socket_path).expect("bind");
    listener.set_nonblocking(true).expect("nonblocking accept");

    let child = spawn_adapter(Some(&socket_path), Some("any-token"), &["git", "status"]);

    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    let mut stream = loop {
        match listener.accept() {
            Ok((stream, _)) => break stream,
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                assert!(std::time::Instant::now() < deadline, "no connection");
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            Err(error) => panic!("accept failed: {error}"),
        }
    };
    stream.set_nonblocking(false).expect("blocking stream");
    let mut len = [0_u8; 4];
    stream.read_exact(&mut len).expect("proposal length");
    let mut proposal = vec![0_u8; u32::from_be_bytes(len) as usize];
    stream.read_exact(&mut proposal).expect("proposal body");
    // The adapter may stop reading and exit part-way through.
    let _ = stream.write_all(&frame);
    drop(stream);

    let output = finish(child);
    let _ = std::fs::remove_dir_all(&base);
    output
}

/// The channel's own frame limit, written out: this pins the value the adapter
/// mirrors by hand.
const EIGHT_MIB: usize = 8 * 1024 * 1024;

#[test]
fn a_real_adapter_process_refuses_a_decision_frame_over_the_limit() {
    let _real_process_slot = RealProcessLimiter::acquire();
    let length = u32::try_from(EIGHT_MIB + 1).unwrap();

    let output = run_against_a_server_answering("over-limit", length.to_be_bytes().to_vec());

    assert_eq!(output.status.code(), Some(3));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("decision frame of 8388609 bytes exceeds the limit"),
        "the adapter should refuse the stated length, not try to read it: {stderr}"
    );
}

#[test]
fn a_real_adapter_process_reads_a_decision_frame_of_exactly_the_limit() {
    let _real_process_slot = RealProcessLimiter::acquire();
    let mut body =
        br#"{"protocol_version":1,"proposal_id":"p","outcome":"approved_once"}"#.to_vec();
    body.resize(EIGHT_MIB, b' ');
    let mut frame = u32::try_from(EIGHT_MIB).unwrap().to_be_bytes().to_vec();
    frame.extend_from_slice(&body);

    let output = run_against_a_server_answering("at-limit", frame);

    assert_eq!(
        output.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}
