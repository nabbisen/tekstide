#!/usr/bin/env bash
# Ablation runner: proves a test can fail, without being able to lose work.
#
#   rfcs/handoffs/ablate.sh <label> <file> <old-text> <new-text> -p <crate> [test-name-filter...]
#
# It **refuses to run unless `git status --porcelain` is empty**, so the
# `git checkout -- <file>` that restores the file afterwards can only ever
# discard the ablation itself. Twice in this project a restore discarded
# uncommitted work (RFC-030 PR-030-D, RFC-052 PR-052-B); vigilance was not the
# fix, this check is. Commit first, then ablate.
#
# Prints the failing test names and restores the file, whatever the result.
#
# ---------------------------------------------------------------------------
# NARROW BY DEFAULT (0.43.0 work order item 2, 2026-12-02)
#
# The caller MUST name the scope: `-p <crate>` (or `--package <crate>`), plus an
# optional test-name filter, e.g.
#
#   rfcs/handoffs/ablate.sh "no skip" crates/tekstide-core/src/agent/launch.rs \
#       'if !is_executable_file(&canonical) {' 'if is_executable_file(&canonical) {' \
#       -p tekstide-core lookup_
#
# Without a scope it refuses with this usage text. `--workspace` / `--all` /
# `--exclude` are refused too, and there is deliberately **no** whole-workspace
# form (no `--i-am-ci` escape hatch either): the owner's Local Machine Resource
# Rules forbid a local whole-workspace suite because CI runs it on the same
# commit, and this script used to always run one (`cargo test --workspace
# --all-targets`) for questions as narrow as "does this one guard go red?". A
# whole-workspace ablation is CI's job, as the containment Standing Watch
# already is each release (real CI pushes: an ablation commit, then its exact
# revert).
#
# The cargo runs go through `heat-guard.sh` (same directory): it waits for the
# machine to be cool and idle, runs at niceness 19, caps jobs/threads, and
# reports duration and peak Tctl.
#
# TWO STEPS, because a build may be paused and a test run may not (0.43.0 work order
# item 3a, review 724). An ablation recompiles the crate under test and everything
# that depends on it; for the GUI crate that build alone reached 93.4 C, past the
# owner's 85 C line, because one `cargo test` cannot be paused (freezing timing-bound
# tests mid-run gives false reds). So:
#   1. `cargo test --no-run --all-targets <scope>` through the guard WITH
#      `--pause-on-heat`: a build has no timing to protect, so the guard may freeze it
#      at 85 C and continue it under 70 C.
#   2. `cargo test --all-targets --no-fail-fast <scope>` through the guard WITHOUT it:
#      by now everything is built, so this is the short, timing-sensitive part.
# A failure in step 1 is reported as a BUILD FAILURE (exit 5) and step 2 is not
# started: a build that does not compile is never a red result for the ablation.
#
# IN-PLACE ONLY. NO WORKTREE. Do not "optimise" this back into a throwaway
# worktree, however tempting a narrow run makes it look:
#  - Restoring with `git checkout -- <file>` rewrites the file, so it gets a new
#    mtime and the next build recompiles it. That is the property a worktree
#    that shared this checkout's `target/` lost in review 720: cargo's
#    fingerprints use paths relative to the package, so it judged the worktree's
#    ABLATED test binary fresh in the main checkout and ran it, giving the
#    reviewer false reds. With a different ablation the same reuse gives a false
#    GREEN. The danger is to whoever runs the tests next.
#  - A worktree with its own target directory avoids that, but costs a full
#    dependency rebuild, which is exactly the heat this script exists to avoid.
#  - A linked worktree's `.git` is a *file*, so
#    `real_repository_filesystem_scan_cost_headless_benchmark` (which asserts it
#    is measuring a real repository) fails there deterministically: a failure
#    that is the instrument, not the ablation.
#
# WHEN THIS SCRIPT IS THE WRONG INSTRUMENT (added 2026-10-11, RFC-059 review 527;
# rewritten 2026-12-02)
#
# Some defects are masked by concurrent noise. RFC-059's first-creation race is
# a SQLite multi-process busy-handler livelock that needs low-noise timing:
# through the old whole-workspace run it did not reproduce in five attempts, and
# in isolation it failed 5 of 5. The narrow mode is the answer to most of that:
# `-p tekstide-core two_real_processes` runs essentially that one test, and
# `--all-targets` builds the helper `[[bin]]`s it spawns (the old advice to run
# `cargo build -p <crate> --bins` first was needed only for a `--lib` run; do not
# pass `--lib` for a test that spawns a helper binary, or it fails with
# "expected the <name> binary at .../target/debug/<name>", which looks exactly
# like the defect failing and is not).
#
# If a defect still cannot be seen through a narrow in-place run, **do not**
# improvise a worktree and do not edit a dirty tree by hand (the clean-tree
# refusal above exists to replace the "the dirty state was only my deliberate
# one-line change" argument). File a review request that says what could not be
# seen and why; the reviewer decides where it runs.
#
# Name the failing tests; the count is not the finding.
# ---------------------------------------------------------------------------
set -u

usage() {
  cat >&2 <<'USAGE'
usage: ablate.sh <label> <file> <old-text> <new-text> -p <crate> [test-name-filter...]

  <old-text> must occur in <file>; its first occurrence is replaced by <new-text>.
  -p <crate> (or --package <crate>) is REQUIRED: the scope is named, never the whole workspace.
  Anything after the scope is passed to `cargo test` (a test-name filter, `--test <binary>`...).
  --workspace / --all / --exclude are refused: a whole-workspace ablation is CI's job.
USAGE
}

if [ $# -lt 4 ]; then
  usage
  exit 2
fi
label=$1; file=$2; old=$3; new=$4; shift 4

# The scope must be named, before anything is touched. Stop at `--`: what follows is for the
# test harness, not cargo.
scoped=0
for arg in "$@"; do
  case $arg in
    --) break;;
    --workspace|--all|--exclude|--exclude=*)
      echo "ablate.sh: refusing -- '$arg' asks for the whole workspace; that is CI's job (see the header)." >&2
      usage
      exit 2;;
    -p|--package|--package=*|-p?*) scoped=1;;
  esac
done
if [ "$scoped" -eq 0 ]; then
  echo "ablate.sh: refusing -- no scope named. Pass -p <crate> (the whole workspace is CI's job)." >&2
  usage
  exit 2
fi

here=$(dirname "$(readlink -f "$0")")
guard="$here/heat-guard.sh"
[ -x "$guard" ] || { echo "ablate.sh: refusing -- $guard is not executable" >&2; exit 2; }

cd "$(git rev-parse --show-toplevel)" || exit 2
if [ -n "$(git status --porcelain)" ]; then
  echo "ablate.sh: refusing -- the working tree is not clean (commit first):" >&2
  git status --porcelain >&2
  exit 2
fi
# The restore trap is armed BEFORE the file is written, so there is no window in which a signal
# leaves it ablated. It is armed only after the clean-tree check above, so the restore can only
# ever discard the ablation (on a file not yet changed it is a no-op).
relay_fifo=
guard_pid=
interrupted=0
trap 'git checkout -- "$file" 2>/dev/null; [ -n "$relay_fifo" ] && rm -f "$relay_fifo"' EXIT
# A signal is passed to the guard (which forwards it to cargo once cargo is running); the
# script then falls through to the restore below instead of dying with the file ablated.
# Until the guard exists there is nothing to pass it to, so the script just exits (and restores).
trap 'interrupted=1; if [ -n "$guard_pid" ]; then kill -TERM "$guard_pid" 2>/dev/null; else exit 130; fi' INT TERM HUP
if ! python3 - "$file" "$old" "$new" <<'PY'
import sys
path, old, new = sys.argv[1:4]
text = open(path).read()
if old not in text:
    sys.exit("ablate.sh: the text to replace is not in " + path)
open(path, "w").write(text.replace(old, new, 1))
PY
then
  git checkout -- "$file"
  exit 2
fi
# From here the file is ablated.
echo "=== $label"
# The whole run goes to a log first, so **the filter below can never be the only
# copy of the evidence**: the failing names are for reading, and the assertion
# messages -- what actually failed, and with which values -- are printed after
# them and kept in full in the log. (RFC-055 review 433: a test failed in an
# ablation run and the filter kept the name and lost the message.)
#
# The guard's own lines ("waiting for ...", "starting ...", pause lines) go to the terminal
# as they happen, since a wait can last many minutes, and ALSO into the log; cargo's output
# goes to the log only. Each step's guard report is printed afterwards.
log="$(git rev-parse --show-toplevel)/target/ablate-last.log"
mkdir -p "$(dirname "$log")"
: > "$log"
relay_fifo="$log.guard-stderr"

step_rc=0
step_started=0
step_bytes=0
# run_step <guard arguments...> -- <command...>: one guarded cargo run, appended to the log.
# Sets step_rc (the guard's exit status), step_started (did the guard actually start the
# command: a refusal or a give-up leaves no failures in the log, which must not read as
# green) and step_bytes (where this step's output begins in the log).
run_step() {
  step_bytes=$(stat -c %s "$log")
  starts_before=$(grep -c '^heat-guard\.sh: starting' "$log")
  rm -f "$relay_fifo"
  mkfifo "$relay_fifo" || exit 2
  ( tee -a "$log" < "$relay_fifo" | grep --line-buffered '^heat-guard\.sh:' >&2 ) &
  relay_pid=$!
  "$guard" "$@" >> "$log" 2> "$relay_fifo" &
  guard_pid=$!
  wait "$guard_pid"; step_rc=$?
  # `wait` returns early when a trapped signal arrives; keep waiting until the guard is gone.
  while kill -0 "$guard_pid" 2>/dev/null; do
    wait "$guard_pid"; step_rc=$?
  done
  guard_pid=
  wait "$relay_pid"   # the log must be complete before it is read
  rm -f "$relay_fifo"
  step_started=1
  [ "$(grep -c '^heat-guard\.sh: starting' "$log")" -gt "$starts_before" ] || step_started=0
}
step_part() { tail -c +$((step_bytes + 1)) "$log"; }
step_report() { step_part | awk '/^heat-guard\.sh: report/ { p = 1 } p'; }

exit_code=0

echo "--- step 1: build (cargo test --no-run), pause-on-heat ON"
run_step --pause-on-heat -- cargo test --no-run --all-targets "$@"
# `interrupted` is checked FIRST: the guard forwards the signal to cargo and exits with cargo's
# non-zero status, which would otherwise read as a build that did not compile (review 725).
if [ "$interrupted" -eq 1 ]; then
  echo "ablate.sh: interrupted during the BUILD step; no result. The tests were not run." >&2
  exit_code=130
elif [ "$step_started" -eq 0 ]; then
  echo "ablate.sh: THE TESTS DID NOT RUN -- the guard exited $step_rc before starting the BUILD step (see its message above)." >&2
  exit_code=4
elif [ "$step_rc" -ne 0 ]; then
  echo "ablate.sh: BUILD FAILED -- the ablated tree did not compile (cargo exited $step_rc). This is NOT a red result for the ablation; the tests were not run." >&2
  # Cut at the guard's report, or the excerpt runs into it and the report prints twice.
  step_part | awk '/^heat-guard\.sh: report/ { exit } 1' | grep -E -A6 '^error' | head -60
  echo "--- guard report (build step)"
  step_report
  exit_code=5
else
  echo "--- guard report (build step)"
  step_report
  echo "--- step 2: tests (cargo test), pause-on-heat OFF"
  run_step -- cargo test --all-targets --no-fail-fast "$@"
  if [ "$interrupted" -eq 1 ]; then
    echo "ablate.sh: interrupted during the TEST step; no result (any failures above or in the log are from a partial run)." >&2
    exit_code=130
  elif [ "$step_started" -eq 0 ]; then
    echo "ablate.sh: THE TESTS DID NOT RUN -- the guard exited $step_rc before starting the TEST step (see its message above)." >&2
    exit_code=4
  else
    step_part | grep -E "^test .*FAILED|^error(\[|:)" \
      | sed 's/^test //; s/ \.\.\. FAILED//' \
      | grep -v "^error: test failed\|^error: [0-9]* targets\? failed"
    if step_part | grep -q "panicked at"; then
      echo "--- assertion messages (full output: $log)"
      step_part | grep -E "panicked at" -A3 | grep -v "^--$" | grep -v "RUST_BACKTRACE" | head -60
    fi
    echo "--- guard report (test step)"
    step_report
  fi
fi
git checkout -- "$file"
if [ -n "$(git status --porcelain)" ]; then
  echo "ablate.sh: the tree is not clean after restoring $file" >&2
  exit 3
fi
if [ "$interrupted" -eq 1 ]; then
  echo "ablate.sh: interrupted; $file restored." >&2
  exit 130
fi
exit "$exit_code"
