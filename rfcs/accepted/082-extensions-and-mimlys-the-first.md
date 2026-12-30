# RFC-082: Extensions, And mimlys The First

Status: **Accepted 2026-12-19 by the owner, with every recommendation** (D1–D4, D6, D7; D5 is
decided after slice B, as recommended). Proposed the same day by the reviewer, on the owner's
direction of that day. Checked against the owner's philosophy on acceptance, as the owner asked: see
*Verified on acceptance*, whose corrections are part of what was accepted. Number taken from the
tree's own maximum plus one. Nothing here is implemented.

## The owner's direction, 2026-12-19

- **Extensions start now or soon.** The reviewer's *"not before 1.0"*
  (`rfcs/handoffs/extensions-and-themes-assessment.md`) is **denied**.
- **mimlys becomes an official extension of Tekstide.** Together they make *"a local platform for
  operating multiple projects developed in collaboration with AI agents."*
- **Appendix A** (*Extensibility and Plugin Architecture*, 2026-07-04, `.git-exclude/specs/`) **may
  be dropped or revised.**
- **Keep learning from Zed and the others,** including their history.

## Summary

Tekstide gets extensions of **two kinds** first:
- **data extensions,** which run no code (themes first, RFC-083);
- **integrations:** an independent program that Tekstide talks to over a declared, versioned
  protocol, in its own process, and that owns its own runtime and its own safety.

**mimlys is the first integration.**
- Tekstide's approval dialog asks mimlys's approval questions.
- The Project Board shows each project's mimlys tasks.
- Tekstide never runs third-party code in its own process. It does not install mimlys, and it does
  not claim to sandbox it.

**Code extensions** (Appendix A's WebAssembly plugins) are **deferred, not dropped.** Nothing asks
for one yet, mimlys included. Each brings a runtime, a host interface and a grant model, which is
more to secure than anything Tekstide has today.

## What exists, verified 2026-12-19

**In Tekstide:**
- **No extension mechanism.** RFC-001 put third-party plugins outside the MVP.
- **A command-approval protocol** (RFC-021, RFC-022): a per-run local socket, peer authentication,
  a structural risk classifier, and single-use decisions recorded in the audit.
  - *What works today* says it is *"built, audited, and proven end to end"*, and that no shipping
    AI CLI speaks it.
  - RFC-069 withdrew the bridge to a CLI Tekstide does not control. The owner's objection was:
    *"taking over a security responsibility while holding none of the control over it."* It left
    the protocol open to *"anything that chooses to speak"* it, as *"cooperation between peers."*
  - **mimlys is such a peer, and the owner controls both sides.** The objection does not apply.
- **A proposal is an exact argv and a working directory** (RFC-021). Tekstide rates its risk from
  the argv. A decision binds to one proposal id, and *edit and approve* re-rates the edited argv.

**In mimlys** (`.git-exclude/projects/mimlys`, at `a2dc22d`):
- **A local runtime for an agent on a model of the user's own.**
  - Each step is validated against grants and budgets.
  - Generated code runs in a WebAssembly sandbox.
  - Files change only in a private copy, and reach the user's files only by a **promotion** the
    user approves.
  - rypsok, its search, is one of mimlys's MCP servers. Tekstide has no reason to reach it.
- **Its contract is frozen at 0.16, and unchanged at 1.0** (its RFC 019, decision 8). The freeze
  covers:
  - the command line and every `--json` field;
  - the event vocabulary;
  - the daemon's frame and hello;
  - two Rust tiers: the adapter interface and the loop interface.
- **The approval card is drawn by mimlys's runtime, never by the model.** The approval record
  carries it as `rendered`, with `approval_id`, `action_hash` and `grant_set_hash` (external design
  §10.2). An approval binds to one action under one grant set.
- **The approve request names only the task** (`ApproveAction { task_id, note }`,
  `mimlys-core/src/api.rs`).
  - mimlys's own follower shows one card, waits for the key, and then approves whatever is pending
    (`follow.rs`).
  - If a second terminal changes the grants in that time, the card is withdrawn and asked again
    under the new grants. The key then approves a request the user did not see.
  - This exists in mimlys under its daemon, with or without Tekstide. **It is put to the mimlys
    team**, and slice A depends on its answer.
- **The daemon's hello refuses a client of another mimlys version.** A client that is not the same
  mimlys release cannot use the socket.

## What the other editors teach

Read in their sources, `.git-exclude/projects/refs-fn-extensions-plugins/` (Zed at `ea378e1`).

**Zed.**
- **Extensions are WebAssembly in `wasmtime`, behind a versioned interface.** The host keeps every
  past version: `extension_api/wit` holds ten, `since_v0.0.1` to `since_v0.8.0`. Once published, a
  host interface is carried for good.
- **Themes, icon themes, languages and grammars can be pure data.** They were the first kinds, and
  they run nothing.
- **Capabilities were added after the ecosystem relied on not having them.**
  - The default grant is everything: any program, any download, any npm package
    (`assets/settings/default.json`).
  - The documentation warns that restricting them *"will likely make many extensions
    non-functional."*
  - The grant list applies to every extension at once (`capability_granter.rs`). A program launch is
    checked against the extension's manifest and the user's list. A download or an npm install is
    checked against the user's list alone.
  - **Lesson:** deny-by-default exists from the first extension, or never.
- **Agents left the extension system.**
  - Zed 1.5.0 deprecated agent-server extensions in favour of a registry of agents that speak the
    Agent Client Protocol (`docs/src/extensions/agent-servers.md`).
  - Zed hosts the conversation. The agent *"usually owns its own runtime, auth, model selection,
    tools, and native configuration"* (`docs/src/ai/external-agents.md`).
  - Zed's sandbox *"does not sandbox … External Agents"* (`docs/src/ai/sandboxing.md`).
  - **Lesson:** an agent is a peer behind a protocol, not a plugin. That is the shape proposed here
    for mimlys.
- **Trust.** Every folder starts in Restricted Mode, which holds back project settings, tasks,
  language servers and MCP servers. Globally installed tools still run (`docs/src/worktree-trust.md`).

**VS Code.**
- Extensions are JavaScript in a separate extension-host process, with **everything the user may
  do**.
- Workspace Trust lets an extension declare whether it runs in an untrusted folder
  (`untrustedWorkspaces`: yes, no or `limited`). The extension makes that declaration; the user
  does not grant it.
- The model is *trust the publisher*.

**Geany.**
- Plugins are C libraries loaded into the editor's own process (`g_module_open`). They can do
  anything, and a crash takes the editor down.
- A newer interface, `PluginExtension`, lets a plugin take over completion, call tips and symbol
  lookup. Its header still calls it *"subject to change."*

## Appendix A, revised

**Kept, because each is right and Zed's history shows what losing it costs:**
- deny by default, from the first extension;
- grants scoped to a project, stored in the user's state and never in the repository;
- the host owns safety: the approval, the trust, the audit, the paste protection and the quit
  question;
- data, not UI: an extension never draws;
- a project's own files never load an extension;
- an update that asks for more is shown as a difference before it runs;
- the audit records an extension's sensitive actions.

**Changed:**
- **Two first kinds, data and integration, instead of WebAssembly first.** Appendix A answered *"how
  does third-party code run safely inside Tekstide?"* mimlys asks something else: *"how does
  Tekstide work with a safe program that runs itself?"* An integration answers that with no
  runtime inside Tekstide.
- **Question 8 is answered: themes are data,** outside any code model (RFC-083).
- **The nine-RFC sequence (P1–P9)** is replaced by this RFC, RFC-083, and an RFC per later kind
  when something needs it.

**Deferred:**
- code extensions (WebAssembly), until a named use needs one;
- a registry or marketplace, until there is more than one official integration.

## What *official* means

- **Tekstide knows the integration by name.** It is built into Tekstide, like a built-in AI CLI
  profile.
- **It is tested in Tekstide's CI against a pinned mimlys release,** and against the oldest
  supported one.
- **It is documented in Tekstide's book,** with what it does and what it does not.
- **Tekstide does not bundle, download or install mimlys.**
  - The user installs it as mimlys's own book says, with its checksums and its attestation.
  - Tekstide finds it by **Tekstide's existing rule for an AI CLI's program**: an absolute path in
    the configuration, or a bare name looked for only in `/opt/homebrew/bin`, `/usr/local/bin` and
    `/usr/bin`, never along `PATH` (*Verified on acceptance*, V1). It checks that the version is
    one Tekstide supports.
  - Otherwise Tekstide says so, naming the version found and the supported range. It never acts on
    a guess.
  - Zed's default grant lets any extension download from anywhere. Tekstide fetching programs would
    put it in the supply chain of every user. It stays out of that chain.

## How mimlys works with Tekstide

**The contract Tekstide uses: mimlys's command line with `--json`, and Tekstide's approval
protocol.**
- **Not the daemon's socket.** Its hello refuses a client of another mimlys version. A client that
  is not mimlys itself would break at every mimlys release. Tekstide runs the user's `mimlys`, and
  that program speaks to its own daemon.
- **Not mimlys's crates linked into Tekstide.** That would put `wasmtime` and mimlys's confinement
  inside Tekstide's process. mimlys's guarantees rest on its own process model.

**Slice 0: what works today, written down.**
- mimlys runs in a Tekstide terminal, as an AI CLI profile, with its own prompts in the terminal.
- A book page says how to set it up, what Tekstide does (the terminal, the trust rule, the quit
  question), and what it does not (it neither sees nor approves mimlys's actions).
- No code.

**Slice A: one question, in Tekstide's dialog.**
- **A mimlys task started from Tekstide asks its approvals in Tekstide's approval dialog only,
  never also in the terminal.** Two places asking one question is two answers waiting to disagree.
- **The dialog shows mimlys's own card, unchanged.**
  - It is framed as mimlys's, and quoted as untrusted text, as RFC-021 renders an argv.
  - The model's reason stays marked untrusted, as mimlys marks it.
- **The decision binds to mimlys's `approval_id`.** A card withdrawn in the meantime is refused, and
  never approved by its replacement. This needs mimlys's answer (above).
- **The protocol gains a second proposal kind:** an action, beside the command. That is a version
  change of RFC-021, and its *unknown version fails closed* rule is unchanged.
- **Edit and approve is not offered for an action.** An edited action is a different action, with
  a different hash.
- **Risk.**
  - Tekstide's classifier reads an argv, and mimlys's actions are not argvs.
  - The dialog says what mimlys declares: its effect (`workspace_write`, `host_write`,
    `external_read`, …) and whether the action can be undone.
  - It says that **mimlys** declares them, in so many words.
  - It does not invent a risk level of Tekstide's own (D4 below).
- **Grants (mimlys's `g`)** stay in mimlys in slice A. The dialog names the command that issues
  one. Tekstide does not hold mimlys's grants.

**Slice B: the board shows mimlys tasks.**
- Each project's tasks are read with `mimlys task list --json` and `mimlys task show --json`.
- The board shows each task's state, what it waits for, its budgets, and whether a promotion is
  pending.
- Tekstide reads them and never writes mimlys's store.
- **A task's state is mimlys's word, shown as mimlys's.** A word Tekstide does not know is shown as
  written, with *"(unknown to this release)"*, as mimlys does for its own readers.

**Slice C: the promotion.**
- A promotion is the moment mimlys's work reaches the user's files. It has **one review, in one
  place.**
- Either it stays in mimlys (`mimlys promote`, with its diff, its backup and its question), or
  Tekstide's change review shows mimlys's promotion plan and sends the decision.
- **Never both.** It is decided when slice B is done (D5 below).

**Throughout:**
- **The trust rule is today's:** no mimlys task starts in a project that is not trusted, as no AI
  CLI run starts there.
- **What Tekstide says about safety is only what Tekstide does.** mimlys's sandbox is mimlys's, and
  the book says so. Tekstide never says it sandboxes or supervises mimlys beyond the one question
  it asks.
- **The quit question** (RFC-081) counts a mimlys task Tekstide started as an agent run.
  - **What a quit does to the task is measured in slice A, not assumed here.** mimlys's first stop
    signal pauses at the next step boundary. Tekstide's exit sweep is bounded at about 3.2 s. A step
    can outlast that.
  - mimlys recovers a task that was killed, and never replays an action that cannot be undone. The
    question must still say what a quit leaves behind.
- **The security review grows.** M14's review gains the protocol's second kind and the reading of
  mimlys's output. That is said in its scope note.

## Checked against the owner's philosophy

- **Finally clean.**
  - No runtime is added inside Tekstide.
  - Each side keeps the safety it already owns.
  - One frozen contract, mimlys's, is the interface.
- **Safe.**
  - Deny by default from the first extension.
  - No program is fetched.
  - A decision binds to the exact card shown.
  - The project trust rule is unchanged.
- **Robust.**
  - An unsupported version is refused, by name.
  - An unknown word is shown, not guessed.
  - Both releases are tested in CI.
- **Users cannot misunderstand.**
  - One question in one place.
  - mimlys's words shown as mimlys's.
  - No claim that Tekstide sandboxes what it does not.
  - One review of a promotion.

## For the owner

| | Decision | Recommended |
|---|---|---|
| D1 | Appendix A revised as above: data extensions and integrations first; code extensions and a registry deferred; its safety rules kept. | Yes |
| D2 | *Official* means known by name, tested in CI against a pinned release, documented; Tekstide never bundles, downloads or installs mimlys. | Yes |
| D3 | Tekstide uses mimlys's `--json` command line and its own approval protocol; not the daemon's socket, not linked crates. | Yes |
| D4 | The approval dialog shows mimlys's declared effect, said to be mimlys's, and no risk level of Tekstide's own. The alternative, rating every action *High* because Tekstide cannot read it, would teach users to ignore the rating. | Yes |
| D5 | The promotion: one review, decided after slice B. | Decide then |
| D6 | **Order.** Slice 0 goes into the next release after 0.44.0. Slice A needs mimlys's frozen contract (its 0.16) and its answer on approving by id. The design of the protocol's second kind starts now, in parallel. | Yes |
| D7 | The letter to the mimlys team (`.git-exclude/upstream/mimlys/send/tekstide-to-mimlys-approving-the-card-that-was-shown-2026-12-19.md`): send it. | Yes |

## Verified on acceptance, 2026-12-19

The owner accepted with every recommendation and asked that each be verified carefully against the
philosophy. Each was re-read against the code it depends on. **Seven corrections, none reversing a
decision.** Each is now part of the RFC.

**V1. Finding mimlys (D2): not along `PATH`.**
- *Proposed:* "on `PATH`".
- *Found:* Tekstide already refuses `PATH` for an AI CLI's program. A bare name is looked for only
  in three system directories (`configuration.md`, `command =`). A `PATH` entry can point into a
  project's own folder, and a planted `mimlys` there would be run.
- *Now:* the existing rule, unchanged.
  - `cargo install` puts mimlys in `~/.cargo/bin`, which is not one of the three directories. The
    book tells the user to give its absolute path.
  - *Safe,* and *not misunderstood:* one rule for every program Tekstide starts.

**V2. The release CI tests against (D2): pinned by its hash.**
- The workflow downloads the pinned mimlys release, checks its SHA-256 and its attestation before
  it runs anything, and holds no secret.
- mimlys is not a Cargo dependency, so the licence gate and the advisory check do not see it.
  Tekstide distributes nothing of it, so neither applies, and the book says that.

**V3. Risk (D4): the risk level also decides interruption and the audit record.**
- *Found:* a proposal rated High or Destructive takes over the screen; Low and Medium wait
  (`approval/arrival.rs`: *"habituation is a security property"*). The audit record of a decision
  carries a risk level.
- *Now:*
  - **An action proposal never takes over the screen.** It waits where a Low or Medium proposal
    waits, counted on the board.
  - Why: mimlys waits without a timeout, and nothing approves itself, so nothing is lost by
    waiting. Deciding how loudly to ask from mimlys's declared effect would let a declaration lower
    Tekstide's guard, which RFC-021's rule 2 forbids.
  - **The audit says that Tekstide did not rate the action,** never a rating it did not make. How
    the durable record holds that (a new value, and what every older reader of the record does with
    it) is designed in slice A, and checked against every reader.
  - *Safe,* and *not misunderstood:* no invented rating, and no false record.
- **The owner may object to "never takes over the screen"**; it is the reviewer's resolution, under
  D4.

**V4. A disconnect (slice A): no record says "rejected" for what was not decided.**
- *Found:* RFC-021 audits an adapter that disconnects as rejected-by-disconnect. For an action
  proposal, mimlys's approval is still pending after Tekstide goes.
- *Now:*
  - Tekstide records the request as **withdrawn without a decision.**
  - mimlys's own commands still answer it, by its `approval_id` (the letter's item 1).
  - The question is in one place **at a time**: Tekstide's dialog while Tekstide asks, mimlys's own
    commands otherwise. A task is never stranded.
  - *Robust,* and *not misunderstood:* the two records never disagree.

**V5. Quitting (slice A): two modes, two truths.**
- *Found:* under mimlys's daemon, a task outlives the process that started it.
- *Now:* the quit question says, for each mimlys task, what a quit does to it:
  - embedded: it pauses at its next step boundary, or what the sweep leaves of it;
  - served: it goes on under mimlys's daemon, and its approvals return to mimlys's own commands.
- Both are measured in slice A, not assumed.

**V6. Which project a task belongs to (slice B).**
- *Found:* `task list --json` does not carry a task's scope; `task show --json` does (`Task::scope`).
- *Now:*
  - A task belongs to a project when its scope's **canonical** path is the project's canonical path.
    That is how trust is bound (*Security decisions*).
  - A task of any other folder is shown under no project.
  - Reading `task show` once per task is measured in slice B. If it costs too much, a `scope` field
    in `task list` is asked of mimlys then; their policy counts it as minor.

**V7. The supported releases (D3).** mimlys's contract is frozen from its 0.16. **Tekstide supports
0.16 and later, and nothing before it.** An older mimlys is refused, by its version.

**Unchanged on re-reading:** D1 (the revision of Appendix A), D3's choice of interface, D5 (later),
D6 (the order), and D7. **The letter is the owner's to send;** this RFC does not send it.

## Revised by the mimlys team's answer, 2026-12-19

The letter is `.git-exclude/upstream/mimlys/send/tekstide-to-mimlys-approving-the-card-that-was-shown-2026-12-19.md`.
The answer is `.git-exclude/upstream/mimlys/receive/2026-12-19-approving-the-card-that-was-shown.md`.

**Item 1, accepted by mimlys as its own defect.**
- `approve` and `reject` take the `approval_id` they answer. A stale id is refused with the error
  kind `state`, naming the request that waits now.
- Their own prompt always sends the id of the card it showed.
- **Timing: mimlys 0.16, before its freeze,** subject to the owner, who owns mimlys too (open list
  D9).

**Item 2, the means declined, and the reason is ours too.** A decision that reached mimlys through
a forwarding channel would come from an end mimlys cannot verify. The approval is the point where a
person stands between the model and an action, and one channel there is the safer design. mimlys
would also carry one application's protocol.

**Slice A, revised: Tekstide answers with mimlys's own commands.**
- **Start** with `mimlys run --detach --json` or `task new --json`. A task with no terminal is never
  asked in one, so the question is in one place by construction.
- **See** each request with `mimlys events <task> --follow --json` (`approval.requested`), and
  `mimlys task show <task> --json` (`pending_approval`: `approval_id`, `rendered`,
  `model_reason`, `arguments` in full).
- **Answer** with `mimlys approve <task> --approval <id> [--note …]`, or
  `mimlys reject <task> --approval <id> [--note …] [--halt]`. Each decision is a run of the user's
  own `mimlys`.
  - **A refusal** (the card is no longer the one pending) shows the new card and says that the
    request was asked again, as mimlys's own prompt does.
  - **The first answer wins,** wherever it came from.
- **What changes in this RFC:**
  - **RFC-021's protocol gains no second kind.** Tekstide's approval socket is not used for mimlys
    at all. D3 now reads: *mimlys's `--json` command line, and its approve and reject commands.*
  - Its V4 (a disconnect) is satisfied without code: nothing is sent, and the request stays pending.
- **mimlys's rules for every place a card is shown,** adopted as slice A's acceptance:
  - `rendered` unchanged, and as mimlys's;
  - the model's reason apart from it, and marked as the model's, not trusted;
  - every argument visible in full before deciding;
  - a note of at most 500 characters.
- **Kept from *Verified on acceptance*:**
  - V3: no screen takeover, and no rating Tekstide did not make;
  - V5: what a quit does, told per mode;
  - V6: tasks mapped by canonical scope;
  - V7: mimlys 0.16 and later.
- **Slice A's design must also settle:**
  - **`--detach` needs mimlys's daemon.** Slice A decides whether Tekstide requires the daemon, or
    also drives an embedded task, whose `approve` runs the task's next steps until it waits again.
    Whichever it is, the book says it, and a refusal is shown as mimlys words it.
  - **Tekstide's own audit** records that the user decided in its dialog, the `approval_id`, and
    mimlys's answer: done, or refused as stale.
  - **The cost of one follower process per task,** measured.

**Checked against the owner's philosophy.**
- *Clean:* no new protocol on either side; one frozen contract.
- *Safe:* one channel for a decision, bound to the exact card.
- *Robust:* a stale answer is refused, not misapplied. A closed Tekstide leaves the question to
  mimlys's own commands.
- *Not misunderstood:* mimlys's rules for showing a card are the dialog's.

**No reply to mimlys is needed.** They asked to be told only if something is lacking, and nothing
is, before slice A's design.

## mimlys 0.16.0 released, 2026-12-26

Read by the reviewer from the release's own notes (`gh release view 0.16.0 -R nabbisen/mimlys`).
**Slice A's two prerequisites are met:**
- **The contract is frozen at 0.16.0,** and 1.0.0 changes nothing it covers. That is V7's floor.
- **A decision names what it answers.** `approve` and `reject` take `--approval ID`, or
  `--plan VERSION`. A decision for a request no longer pending is refused as `state`, and decides
  nothing. That is the fix asked for on 2026-12-19, under the flag name the answer promised to give
  with the release.

**Also relevant to slice A:**
- a second stop signal under `--json` now writes an error of the kind `interrupted`;
- the crates are not a library, so Tekstide drives `mimlys` by its commands only, as slice A
  already does.

**Checked against the source as well,** in the owner's copy at the `0.16.0` tag (`41217b5`):
- `docs/src/maintainers/contract.md` opens with "Frozen at 0.16.0".
- `crates/mimlys/src/cli.rs` gives `approve` and `reject` `--approval ID`, which conflicts with
  `--plan`. It is refused, deciding nothing, when the request is no longer pending.
- **The flag also takes a prefix of four characters or more. Slice A always passes the full
  `approval_id`** that `task show --json` gave for the card shown, never a prefix. The card shown
  and the request answered are then the same by construction, not by a match.

**Slice A's order follows RFC-083 T4,** which is in progress. Tekstide supports mimlys 0.16.0 and
later.

## Ordered 2026-12-27: slice 0's facts and slice A's spike

The order is `rfcs/handoffs/rfc-082-slice-0-and-a-spike-work-order.md`, review 770.
- **Part 1, the facts for slice 0's book page,** measured in a Tekstide terminal: the profile, the
  prompt, the trust rule and the quit question. The page itself is the reviewer's.
- **Part 2, twelve questions slice A's design depends on,** each answered by running mimlys 0.16.0
  from its checked release archive:
  - on the scripted `fake` backend, so no model runs;
  - in a throwaway store, so the real store and daemon are never touched.
- **What the facts settle is decided by the reviewer** in slice A's order:
  - daemon or embedded;
  - the follower's cost;
  - how the dialog shows `rendered` both unchanged and safely;
  - whether plans are in slice A.
- *Calm:* the design is not guessed from documentation. Each choice rests on a measured answer.

## Decided 2026-12-27: on the spike's facts (review 770)

**First, a defect of Tekstide's own, ordered ahead of slice A.**
- An AI CLI run's terminal is never shown: it stays `Hidden`, and only `Primary` takes keys.
- So no interactive AI CLI, mimlys included, can be used in the window.
- The order is `rfcs/handoffs/ai-cli-run-reachable-work-order.md`, review 771.
- **Slice 0's page waits for it.**

**Slice A, decided:**
1. **Served only.**
   - Started with `run --detach --json`. mimlys's refusal without a daemon is shown as mimlys words
     it.
   - Tekstide runs mimlys's commands itself, with `XDG_RUNTIME_DIR` passed.
   - Why:
     - an embedded task holds the store, and leaves no asker;
     - an embedded task killed mid-step is left `recovery pending`;
     - a served task stays answerable after Tekstide quits (V4, V5).
2. **No follower per task:** `events --json --since <position>`, polled only while a task Tekstide
   started is live; `task show --json` for the task that changed. The interval is measured in the
   slice.
3. **The card comes from `task show --json` only.**
   - `rendered`, as mimlys's, through Tekstide's escaping renderer.
   - `arguments[].value` in full: `rendered` is cut at about 3 700 characters.
   - `model_reason` apart, as the model's, untrusted, and escaped.
   - The decision sends the full `approval_id` read with the card.
   - Both stale refusals mean "decided elsewhere": read again.
   - A note is capped at 500 code points.
4. **Plans are out of slice A.**
   - Tekstide never passes `--plan-first`.
   - A task waiting for a plan is shown with the command that answers it.
5. **The version comes from `mimlys --version`.** Anything before 0.16.0 is refused: 0.15 has no
   `--approval`.
6. **A task's project:** `scope.root` against the project's canonical path (V6).

*Checked against the philosophy.*
- *Safe:* one channel, the exact card, and escaping that does not trust mimlys's sanitizer.
- *Robust:* nothing waits on a process that never exits.
- *Not misunderstood:* a plan is never shown as nothing to answer, and the quit question will tell
  the truth per mode.

## Decided 2026-12-29: slice 0's page, and slice A ordered

**Slice 0 is written.** The page is `docs/src/users/mimlys-in-a-terminal.md`, on review 770's
facts, now that review 771 shows the run's terminal.
- Tekstide passes an AI CLI no arguments and no `HOME`, so the profile's `command` is a short script
  that gives mimlys its home and asks for the goal.
- The reviewer ran that script, as the page gives it, with Tekstide's exact environment, on a pty,
  against mimlys 0.16.0 from its checked archive on the fake backend. The goal was read, the card was
  shown, and `a` approved it.

**Slice A is ordered** in `rfcs/handoffs/rfc-082-slice-a-work-order.md`, as two reviews:
- Part 1 (772): start, follow, and show;
- Part 2 (773): answer.

**Decided with it, beyond *Decided 2026-12-27*:**
1. **Tekstide never starts mimlys's daemon.**
   - A daemon started on demand takes the environment of the command that started it, and with it
     the model's secrets. Tekstide's environment is not the user's shell.
   - So Tekstide reads `daemon status` before each writing command, and sends nothing without a
     daemon. It also says so when the daemon's pid changed under it.
2. **The environment Tekstide passes mimlys:** `PATH=/usr/bin:/bin`, `LANG` and `LC_ALL`, plus
   `HOME`, `USER`, `LOGNAME`, `XDG_CONFIG_HOME`, `XDG_DATA_HOME` and `XDG_RUNTIME_DIR` when set.
   - `[mimlys] config` is passed as `--config`.
   - No `MIMLYS_*` variable is forwarded.
3. **Supported: from 0.16.0, up to but not including 2.0.0.** V7 said "0.16 and later". A major
   release may change the frozen contract, and Tekstide reads it before trusting it.
4. **The goal comes after `--`, and a note is one `--note=` argument.** A goal can never add a grant
   or move the scope. A test proves it against the real mimlys.
5. **The decision has its own dialog,** framed as mimlys's, beside the command-approval dialog,
   which is unchanged. RFC-021's types are not stretched to carry an action they cannot rate.
6. **The audit gets a family of its own, `mimlys`, in schema 5,** with `risk_level` null by its
   `CHECK`. That settles V3's question: "Tekstide did not rate it" is true by construction, and an
   older reader refuses the store whole, as for schema 4.
   - A decision is two rows, `authorized` before the command and its closing row after.
   - `decided_elsewhere` and `outcome_unknown` are new reasons. A timed-out decision is never
     recorded as decided or refused.
7. **The quit question does not count a mimlys task as an agent run,** and is not opened by one.
   This revises *Throughout*'s sentence: under the daemon, a quit ends nothing of the task. When the
   question opens for another reason, one line says the tasks go on and how they are answered.
8. **What Tekstide follows is in memory,** per open project.
   - Closing the project stops it, and so does a change to `[mimlys]`.
   - Slice B's board, which finds tasks by their scope, replaces any list Tekstide would keep.
9. **Answering needs a trusted project,** as starting does. Following only reads.
10. **Tested in CI** against mimlys 0.16.0's Linux archive, pinned by its SHA-256 and its
    attestation, in a job that holds no secret (V2). macOS is not tested in CI yet, and the book
    says so.

*Checked against the philosophy.*
- *Safe:*
  - no daemon carries Tekstide's environment by Tekstide's act;
  - a goal or a note is never read as an option;
  - the decision binds to the card on screen;
  - the record never claims a rating or an outcome Tekstide does not have.
- *Robust:*
  - every command is bounded;
  - a word or a field Tekstide does not know is shown, not guessed;
  - nothing waits on a process that never exits.
- *Not misunderstood:*
  - a mimlys task is never called an agent run that a quit ends;
  - a list says that it holds only what was started here.

## Slice A, part 1 accepted 2026-12-30 (review 772)

Built in `9a71b3b8` and `8bb2c2a0`, completed in round 2 by `55bd26c4` and `932f8d49`. Tekstide
starts a task, follows it, and shows its card read-only, with the commands that answer it. What
review 772 settled beyond the order:

1. **Events first, then `task show`,** when following begins: a cursor taken after the read could
   sit behind an event and never trigger one.
2. **A NUL is dropped where it is typed or pasted,** rather than refused: it cannot be seen, and
   mimlys is never given one.
3. **A waiting task is counted on the Project Board and in the status bar,** in a field of its own
   (`status-bar-mimlys-waiting`), never inside Tekstide's own approval count. mimlys's requests
   can expire, and an expiry counts as a rejection, so a waiting task must be seen where one works.
   It is not counted by a project's close or by the quit question: nothing of the task is lost.
4. **A start's audit row:** `applied` with the task id; `failed` and `runtime_failure` when mimlys
   refused; `failed` and `outcome_unknown` when the deadline passed or the answer could not be read.
   A start refused before anything was sent records nothing.
5. **A `task show` about another task than the one asked for is unreadable.** The scope is compared
   as text with the project's canonical root.
6. **A path that is not valid UTF-8,** the project's root or the program's resolved path, is
   refused before anything runs, and the types allow no lossy form.
7. **A preflight's answer for settings no longer in force is dropped,** and starting re-checks
   trust, settings and runner before it sends.
8. **The runner kills the direct child at the deadline,** not a process group: the commands that
   only read start nothing, and a daemon mimlys might start detaches itself and is reported by the
   pid check.

Found on the way, and on the open list: F15, F16, F17. Part 2 (review 773) is next.

## Slice A, part 2 accepted 2026-12-30 (review 773)

Built in `8277859c`, completed in round 2 by `4e72fac9`. From a trusted project's card, Tekstide
approves, rejects, or rejects and halts a mimlys request, with an optional note. **Slice A is
complete.** What review 773 settled beyond the order:

1. **A reject is sent even when its `authorized` row cannot be written;** no closing row is then
   attempted. **An approval is never sent without its row.** This is command approval's rule: a
   record must never stop someone from refusing an action, and an unanswered request may expire
   into a rejection anyway.
2. **When an approval's row cannot be written, the card says so** (`mimlys-decision-not-recorded`).
   Command approval says nothing in that case; that is U11 on the open list.
3. **mimlys's `approval.decided` does not carry the note.** The order assumed it did; it does not
   in 0.16.0, and 0.17.0 adds no field. The end-to-end test pins what is observable instead: a note
   of `--halt` is one `--note=` argument, the approval is applied, and the task is not halted.
4. **An exit 0 with an unreadable answer is `outcome_unknown`,** not `applied`.
5. **mimlys 0.17.0** (2026-12-29) changes nothing its contract covers. CI's end-to-end job runs
   both 0.16.0, the floor, and 0.17.0, each pinned by its SHA-256 and checked by its attestation.
   Its two changes Tekstide meets, a panic's exit 101 with no error document and a client refusing
   a daemon of another release, are already read honestly: as not known, and as mimlys's refusal.

## Corrected by the mimlys team, 2026-12-30: what a run without its worker loses

Review 770 read `status`'s `tier: "core"`, with every clause `unavailable`, as a run that has lost
its confinement, and this RFC, the book and the Start dialog's tier line said so ("without its
sandbox", "some of its sandbox is unavailable"). **The mimlys team's answer**
(`.git-exclude/upstream/mimlys/receive/2026-12-30-a-run-without-its-worker.md`):
- **the built-in file tools never run in the worker.** They run in `mimlys`, through one handle
  rooted at the task's private copy, in either tier. The `write_file` we saw approved ran exactly as
  with the worker;
- **the worker runs only `run_script`, `run_wasm` and host tools.** Without it, host tools are not
  offered, and scripts and WebAssembly end as `host_fault`, `unavailable`;
- `core` is a supported tier. mimlys will reword its glossary and Install page, and make `status`
  name the missing file; no contract change.

So a tier that is not `full` means **fewer tools, not less confinement.** The book is corrected
(both mimlys pages). The Start dialog's `mimlys-tier` string is corrected before the next release
(U12 on the open list).
