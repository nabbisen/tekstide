//! RFC-021: command approval model and adapter capability.
//!
//! This module defines the sideband approval protocol between an AI CLI
//! adapter and Tekstide. It is headless product code, not a spike --
//! everything here is a security boundary in the same sense as
//! `audit::record` and `runtime::terminal::security`: untrusted input in,
//! fail-closed decisions out.
//!
//! PR-021-B: protocol message types and bounded validation.
//! PR-021-C: structural risk classifier.
//! PR-021-D: the sideband channel.
//! PR-021-E1: the trusted-context coordinator -- verified cwd,
//! proposal-id uniqueness, single-use decisions.
//! PR-021-E2 (this slice): the `CommandDecision` round trip, audit-family
//! wiring, edit-and-approve reclassification.

mod arrival;
mod channel;
mod coordinator;
mod protocol;
mod risk;

pub use arrival::should_promote_to_modal;
pub use channel::{
    APPROVAL_SOCKET_PATH_ENV_VAR, APPROVAL_TOKEN_ENV_VAR, AcceptedProposal,
    ApprovalChannelDirectory, ApprovalChannelEndpoint, ApprovalChannelError,
    ApprovalChannelErrorReason, ApprovalChannelPathError, ApprovalChannelPathErrorReason,
    ApprovalChannelPathRequest, ApprovalChannelPathResolver, ServeShutdown,
    inject_token_into_environment,
};
pub use coordinator::{
    ApprovalCoordinator, ApprovalQueueLimitScope, ApprovalQueueLimits, AuditIntegrationFailure,
    CommandAuditRecorder, DecideOutcome, NoAuditStore, ReceiveOutcome, SimpleDecision,
};
pub use protocol::{
    CommandDecision, CommandProposal, DecisionOutcome, DecisionValidationError,
    DecisionValidationErrorReason, MAX_ARGV_ENTRIES, MAX_ARGV_ENTRY_LEN, MAX_ARGV_TOTAL_LEN,
    MAX_CWD_LEN, MAX_EFFECTS_HINT_LEN, MAX_INTENT_LEN, MAX_PROPOSAL_ID_LEN, MAX_TOKEN_LEN,
    PROTOCOL_VERSION, ProposalId, ProposalValidationError, RunCapabilityToken,
    UntrustedEffectsHint,
};
pub use risk::{RiskAssessment, RiskReason, classify};

/// RFC-022 PR-022-C: `ApprovalChannelEndpoint::bind` returns the freshly
/// generated token as a raw `String` (its own doc comment: delivering it
/// is the *caller's* job, not this module's), but `inject_token_into_environment`
/// takes a validated `RunCapabilityToken`. A production caller outside
/// `approval` -- `agent::launch`, binding a channel as part of preparing
/// an adapter launch -- needs to bridge that gap. `protocol::validate_token`
/// already does exactly this (it is what `ApprovalChannelEndpoint::bind`
/// itself calls internally to build its own `expected_token`), but
/// `protocol` is a private submodule, so `pub(crate)` on the function
/// alone was not reachable from outside `approval` -- every segment of a
/// path must be visible, not just the final item. Re-exported at
/// `pub(crate)` here, one hop wider than before, not `pub`: still
/// unreachable from outside this crate.
pub(crate) use protocol::validate_token;

#[cfg(test)]
mod tests;
