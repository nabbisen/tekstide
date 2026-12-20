# Tekstide

A local-first, multi-project AI-CLI development workbench.

**Linux, and macOS on Apple Silicon.** macOS is verified by its full test suite and a rendered
window capture on GitHub's hosted macOS runners in CI; no human has interactively used it yet. **No screen-reader
support**, for the life of the `iced` substrate decision. Both hold for every page in this book;
this is the one a reader reaches first.

This book is assembled from the repository's canonical documents rather than restating
them. Where a document already has a canonical home in the repository — `ARCHITECTURE.md`,
`CHANGELOG.md`, `ROADMAP.md`, and from the RFC tree `delivery-plan.md` and `future-work.md` —
its chapter is an `{{#include}}` of that file, so there is exactly one place to edit and no copy
that can drift. The RFCs themselves are not in the book.

Chapters the book **owns** are the exception, and what separates them is where the content's
canonical home is rather than how important the content is: a chapter owns what no file
outside `docs/` owns. This page is one. So is
[Security decisions](./contributors/security-decisions.md), which says as much in its
opening sentence — someone asking *"why does it behave like this?"* needs one place to look,
and neither an RFC nor a review note is that place.

That division is deliberate. This project has repeatedly found documentation asserting
things the code had stopped doing — a README that said "there is no editor" after the
editor shipped, four releases describing themselves as unreleased release candidates, a
board that reported a feature as unimplemented while it ran. A book that paraphrased its
sources would add a fourth place for that to happen.

## What is here, and what is not

`docs/` was created 2026-08-15 at the owner's direction, ahead of RFC-029 (M14), which
owns the full by-persona structure. **This skeleton deliberately does not pre-empt that
decision.** The three sections below are the minimum needed to be useful today, chosen to
be easy to restructure rather than to be final:

- **For users** — how to install and run it.
- **For contributors** — the architecture, the conventions, what is scheduled and what is
  deferred.
- **Project record** — what shipped and what is planned.

When RFC-029 designs the real persona structure, this becomes an input to that work, not a
constraint on it. Chapters that turn out to be wrong should be moved or deleted rather than
preserved for continuity.

## Reading order

If you are new and intend to contribute, read
[Architecture](./contributors/architecture.md) first — it carries the crate boundary, the
invariants, and the evidence conventions that every RFC in this project inherits.

If you want to use it, [Getting started](./users/getting-started.md).

## What Tekstide does not do yet

The [changelog](./record/changelog.md) states this per release, and it is worth reading
before the feature list: this project's convention is that a release note carries more
stated limitations than claimed capability. Deferred work is tracked in
[Deferred work](./contributors/future-work.md), which is a live index rather than a wish
list — items leave it only when they are done or explicitly rejected.
