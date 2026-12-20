# Security decisions, and why

This page is the **canonical home** for security decisions and the reasoning behind them.

RFCs record how a design was arrived at, and review notes record the argument that produced
it — but neither is where someone goes to ask *"why does it behave like this?"* This page is.
Where an RFC needs one of these decisions, it points here rather than restating it, so there
is one wording to keep true.

## Workspace trust

### What granting trust actually authorises

**Files inside the trusted folder may configure Tekstide and cause programs to run.**

That is the whole grant, in the only form worth reading, and it is what the dialog says.

**Today it changes one thing: whether an AI CLI run can start.** Tekstide has no other feature
that a folder's files could use to run a program: no language servers, plugins, tasks or
workspace configuration. Any such feature that arrives is held to this grant, and this page will
name it.

**Through `0.43.0`, the Project Board said otherwise.** A Restricted project's row counted nine
*"blocked automations"*, and named them: language servers, plugins, tasks and others. Tekstide has
none of them, so nothing was being blocked, and the one thing Restricted refuses, an AI CLI run,
was not named.

**It is also what every AI CLI run needs.** No run starts in a project that is not trusted,
whatever its profile: the built-in one, or one defined in your configuration file. An AI CLI reads
the folder's own configuration files, so starting one is the sentence above in its plainest form.
Through `0.43.0`, a configuration-defined profile was not held to this; the changelog's security
entry says what that allowed.

Opening a folder never grants trust. That has been the rule since RFC-004 and this does not
change it.

### Decision: trust persists across sessions

*Decided 2026-08-17 by the project owner.*

A trusted project stays trusted after you close and reopen Tekstide. You are not asked again.

**Through `0.43.0`, this decision was not carried out.** A grant was never saved, and every project
came back Restricted at the next start. It now is: a grant or a revoke is saved at once. Trust comes
back only when the saved list and the audit store's own record agree. Two things follow from that:
- **A grant whose audit record cannot be written lasts for this session only.**
- **Purging a project's audit records revokes its trust** from the next start, because the record
  the grant is checked against is gone.

**Why, given it is the less cautious option.** The alternative — asking on every launch —
trains people to dismiss the prompt without reading it. **A trust prompt users click through
is worse than no prompt at all**, because it produces a record of consent nobody actually
gave. That failure is well established and it is the same one Tekstide's command-approval
design is built to avoid.

**What this genuinely costs, stated plainly rather than discovered later:**

- **A folder's contents change after you trust it.** You trust a project today; tomorrow you
  pull a colleague's commit that adds a workspace config file. Trust already covers it, and
  it loads without asking.
- **An AI agent's own output inherits that trust.** An agent writing files into a trusted
  folder is writing files that Tekstide will then trust — this session and every session
  after. The grant outlives the reason you made it.
- **Trust accumulates.** After a year you may have many trusted folders and no memory of
  granting them.

**What makes that acceptable**, and each is a requirement rather than an intention:

1. **Revoking is always available** — trust is never one-way.
2. **Trust state is visible on the project board**, so you can see what you have granted
   without remembering it.
3. **The dialog says the folder's contents, present and future** — not "this project," which
   invites you to think only of the files you wrote yourself.

### Decision: trust binds to the canonical path

*Decided 2026-08-17 by the project owner.*

Trust is recorded against the folder's **canonical path** — the location with all symbolic
links resolved — rather than the path as you typed or selected it.

**What that difference produces.** Suppose you trust `/home/you/work/myproject`, where `work`
is a symbolic link to `/mnt/data/work`.

If trust were recorded against the path *as written*, then anything that later changes where
`work` points — a script, a package manager, a repository you cloned — leaves the literal path
identical. Reopening it matches, trust applies, and **an entirely different folder's contents
now run with the trust you granted to something else.**

Recorded against the canonical path, the resolved location no longer matches what you
trusted. You are asked again, correctly, because it genuinely is a different folder.

**The cost:** if you legitimately move a project — a mount point changes, you reorganise
directories — its canonical path changes and you will be asked again. That is mild friction,
traded against a silent redirection of trust, and the trade is not close.

**One limit worth knowing.** Resolving symbolic links when a project is opened cannot fully
close the gap, because what a path resolves to can change between the moment it is checked
and the moment it is used. That is inherent to filesystems, not specific to this design.

### Still open

Whether trust should expire on its own — for example when a project's git remote changes —
has been an open question since RFC-004 and is not settled here.

## Dependencies and licences

*Decided 2026-12-02 by the project owner:* Tekstide stays Apache-2.0, MPL-2.0 dependencies are
accepted, and GPL and LGPL never are. A crate that offers a permissive licence as an alternative to
a GPL-family one is used under the permissive licence.

The licence of every Rust crate Tekstide can be built with is checked in CI with `cargo-deny`,
against an allow-list of permissive licences and MPL-2.0; GPL and LGPL are refused. Security
advisories are checked with `cargo-deny` whenever the dependencies change, and for every release
candidate.
Bundled assets and C sources are listed by hand in `NOTICE`.
