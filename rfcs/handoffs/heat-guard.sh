#!/usr/bin/env bash
# Heat guard: waits, throttles, watches and reports around one heavy local command.
#
#   rfcs/handoffs/heat-guard.sh [--max-wait SECONDS] [--jobs N] [--expect SECONDS] -- <command...>
#
# This is the wrapper the owner's Local Machine Resource Rules ask for ("a wrapper that
# waits, throttles, pauses and reports"; see local-cpu-and-heat-budget.md, "What the rules
# leave to this project to fix"). Every heavy local run goes through it.
#
# BEFORE STARTING it waits until all three hold, and says what it is waiting for:
#   - Tctl is under 70 C (the rules' resume line);
#   - load1 is no more than half the cores;
#   - no other `cargo` process is running on the machine (one heavy run at a time).
# It gives up after --max-wait seconds (default 2700 = 45 min) rather than waiting forever.
#
# THROTTLE: the command runs under `nice -n 19` and `ionice -c 3`, with CARGO_BUILD_JOBS and
# RUST_TEST_THREADS both set to --jobs (default 8; at most half the cores, i.e. 16 here).
# 8 is the default because `--test-threads=16` alone crossed 85 C from a 65 C start on
# 2026-12-01 (review 720). The guard SETS both variables, so an exported larger value in the
# caller's environment does not get through. What it cannot do is stop the command's own
# arguments (`-j 32`, `--test-threads=32`) from overriding them; do not pass those.
# `nice -n 19` is RELATIVE: it adds 19 to the caller's own niceness (clamped to 19). Run from a
# shell already at -4 the command ends up at 15, not 19. That is what the rules' wording means
# and the guard does not second-guess the caller's priority.
#
# WATCH, DO NOT FREEZE: while the command runs, Tctl is sampled every 3 s. The guard does NOT
# SIGSTOP (or otherwise pause) the command when it crosses 85 C. Many of this suite's tests
# are timing-bound (PTY polls, socket tests); freezing them mid-run produces false reds, and
# the flake register would then record the guard's own effect as a flake. The rules pause NEW
# work, so the guard pauses between commands, not inside one: a crossing is stated in the
# report, and the next run through the guard waits for under 70 C again, as every run does.
# Do not "improve" this into a mid-run pause.
#
# TCTL, ONLY: the temperature is `Tctl` of the k10temp chip, from `sensors`. Never Tccd1 /
# Tccd2 and never an average: the two dies differ by about 40 C on this machine, measured at
# the same moment. If Tctl cannot be read the guard REFUSES (exit 2); it does not guess.
#
# STALL: --expect SECONDS is optional. If the command runs for longer than three times that,
# the guard terminates it (its whole process group: TERM, then KILL after 10 s), reports a
# stall, and exits 124. This is the rules' "stop what stalls".
#
# REPORT, on stderr, on exit: duration, time spent waiting, starting and peak Tctl, starting
# load1, and whether 85 C was crossed. The command's stdout/stderr pass through untouched.
#
# EXIT CODES: the command's own status; except 2 = refused (bad usage, missing tool, or Tctl
# unreadable), 3 = gave up waiting (--max-wait), 124 = stalled and killed. These can collide
# with a command's own codes; the guard always says on stderr which of its own it meant.
#
# The command runs in its own process group (so a stall kill reaches its children) and should
# not read from the terminal: a background group that reads the tty is stopped by the kernel.
# Interrupting the guard (INT/TERM/HUP) is forwarded to that group.
set -u
export LC_ALL=C

PAUSE_AT_T10=850      # 85.0 C, in tenths: a run that reaches this is reported
RESUME_BELOW_T10=700  # 70.0 C, in tenths: a run may start only below this
DEFAULT_JOBS=8
SAMPLE_EVERY_MS=3000
POLL_SECONDS=5
STALL_FACTOR=3
KILL_GRACE_SECONDS=10

usage() {
  cat >&2 <<'USAGE'
usage: heat-guard.sh [--max-wait SECONDS] [--jobs N] [--expect SECONDS] -- <command...>

  --max-wait SECONDS  give up waiting to start after this long (default 2700, exit 3)
  --jobs N            CARGO_BUILD_JOBS and RUST_TEST_THREADS (default 8; at most half the cores)
  --expect SECONDS    kill the command if it runs for more than 3x this (reports a stall, exit 124)

Waits for Tctl < 70 C, load1 <= half the cores and no other cargo process; runs the command
under nice -n 19 / ionice -c 3; samples Tctl every 3 s (never pauses the command); reports.
Refuses (exit 2) if Tctl cannot be read.
USAGE
}

refuse() { echo "heat-guard.sh: refusing: $1" >&2; exit 2; }
refuse_usage() { echo "heat-guard.sh: $1" >&2; usage; exit 2; }

is_uint() { case $1 in ''|*[!0-9]*) return 1;; esac; return 0; }

# --- arguments ------------------------------------------------------------------------
max_wait=2700
jobs=$DEFAULT_JOBS
expect=
while [ $# -gt 0 ]; do
  case $1 in
    --) shift; break;;
    -h|--help) usage; exit 0;;
    --max-wait|--jobs|--expect)
      [ $# -ge 2 ] || refuse_usage "$1 needs a value"
      is_uint "$2" || refuse_usage "$1 needs a whole number, got '$2'"
      case $1 in
        --max-wait) max_wait=$2;;
        --jobs) jobs=$2;;
        --expect) expect=$2;;
      esac
      shift 2;;
    *) refuse_usage "unknown argument '$1' (the command goes after --)";;
  esac
done
[ $# -ge 1 ] || refuse_usage "no command given (put it after --)"

# --- the tools it depends on: refuse rather than quietly drop a protection ------------
for tool in sensors pgrep nice ionice nproc awk sleep paste; do
  command -v "$tool" >/dev/null 2>&1 || refuse "required tool '$tool' is not on PATH"
done
[ -r /proc/loadavg ] || refuse "/proc/loadavg is not readable"
[ -n "${EPOCHREALTIME:-}" ] || refuse "needs bash 5 (EPOCHREALTIME)"
command -v "$1" >/dev/null 2>&1 || refuse "command '$1' not found"

cores=$(nproc) || refuse "cannot read the core count"
half=$(( cores / 2 ))
[ "$half" -ge 1 ] || half=1
if [ "$jobs" -lt 1 ] || [ "$jobs" -gt "$half" ]; then
  refuse "--jobs $jobs is outside 1..$half (half of $cores cores)"
fi
if [ -n "$expect" ] && [ "$expect" -lt 1 ]; then
  refuse_usage "--expect needs at least 1 second"
fi

# --- helpers ---------------------------------------------------------------------------
now_ms() { local t=$EPOCHREALTIME; t=${t//[.,]/}; echo $(( t / 1000 )); }

# Hottest Tctl of any k10temp chip, in degrees C with one decimal. Fails if there is none.
read_tctl() {
  sensors 2>/dev/null | awk '
    BEGIN { newblock = 1 }
    /^[ \t]*$/ { newblock = 1; next }
    newblock { chip = ($0 ~ /^k10temp-/); newblock = 0; next }
    chip && /^Tctl:/ {
      v = $0; sub(/^Tctl:[ \t]*/, "", v)
      if (match(v, /^[+-]?[0-9]+(\.[0-9]+)?/)) {
        t = substr(v, RSTART, RLENGTH) + 0
        if (!seen || t > max) max = t
        seen = 1
      }
    }
    END { if (seen) printf "%.1f\n", max; else exit 1 }'
}

# "77.4" -> 774. read_tctl always prints exactly one decimal.
tenths() { local t=$1; echo $(( 10#${t/./} )); }

read_load1() { awk '{ print $1 }' /proc/loadavg; }
load_within_half() { awk -v l="$1" -v h="$half" 'BEGIN { exit !(l <= h) }'; }
# One heavy run at a time: a cargo of ours would be a child of this script, and none exists yet.
other_cargo() { pgrep -x cargo 2>/dev/null | paste -sd, -; }

# --- wait until it is allowed to start -------------------------------------------------
wait_begin_ms=$(now_ms)
deadline_ms=$(( wait_begin_ms + max_wait * 1000 ))
last_said=
last_said_ms=0
while true; do
  tctl=$(read_tctl) || refuse "Tctl cannot be read from sensors (k10temp); not guessing"
  load1=$(read_load1)
  cargos=$(other_cargo)
  reasons=
  key=
  [ "$(tenths "$tctl")" -lt "$RESUME_BELOW_T10" ] || { reasons="Tctl ${tctl} C (needs < 70)"; key=T; }
  load_within_half "$load1" || { reasons="${reasons:+$reasons; }load1 $load1 (needs <= $half)"; key=${key}L; }
  [ -z "$cargos" ] || { reasons="${reasons:+$reasons; }another cargo is running (pid $cargos)"; key=${key}C; }
  [ -z "$reasons" ] && break
  now=$(now_ms)
  if [ "$now" -ge "$deadline_ms" ]; then
    echo "heat-guard.sh: gave up after $(( (now - wait_begin_ms) / 1000 )) s: still waiting for: $reasons" >&2
    exit 3
  fi
  # Say it when WHICH condition blocks changes (not when a number moves), and at least once a
  # minute while it does not.
  if [ "$key" != "$last_said" ] || [ $(( now - last_said_ms )) -ge 60000 ]; then
    echo "heat-guard.sh: waiting for: $reasons" >&2
    last_said=$key
    last_said_ms=$now
  fi
  left=$(( deadline_ms - now ))
  if [ "$left" -lt $(( POLL_SECONDS * 1000 )) ]; then
    sleep "$(awk -v ms="$left" 'BEGIN { printf "%.3f", ms / 1000 }')"
  else
    sleep "$POLL_SECONDS"
  fi
done
start_ms=$(now_ms)
waited_ms=$(( start_ms - wait_begin_ms ))
start_tctl=$tctl
start_load1=$load1

# --- run it ----------------------------------------------------------------------------
peak_t10=$(tenths "$start_tctl")
peak_tctl=$start_tctl
unreadable=0
sample() {
  local t
  if t=$(read_tctl); then
    if [ "$(tenths "$t")" -gt "$peak_t10" ]; then peak_t10=$(tenths "$t"); peak_tctl=$t; fi
  else
    unreadable=$(( unreadable + 1 ))
  fi
}

export CARGO_BUILD_JOBS=$jobs RUST_TEST_THREADS=$jobs
stalled=0
signalled=
child=
forward() {
  signalled=$1
  [ -n "$child" ] && kill -"$1" -- "-$child" 2>/dev/null
}
trap 'forward INT' INT
trap 'forward TERM' TERM
trap 'forward HUP' HUP

echo "heat-guard.sh: starting (Tctl ${start_tctl} C, load1 ${start_load1}, jobs/threads ${jobs}, nice -n 19, ionice -c 3): $*" >&2
# Job control only so the command gets its own process group (pgid == pid); see the header.
set -m
nice -n 19 ionice -c 3 "$@" <&0 &
child=$!
set +m

stall_limit_ms=
[ -n "$expect" ] && stall_limit_ms=$(( expect * STALL_FACTOR * 1000 ))
last_sample_ms=$start_ms
while kill -0 "$child" 2>/dev/null; do
  now=$(now_ms)
  if [ $(( now - last_sample_ms )) -ge "$SAMPLE_EVERY_MS" ]; then
    sample
    last_sample_ms=$now
  fi
  if [ -n "$stall_limit_ms" ] && [ "$stalled" -eq 0 ] && [ $(( now - start_ms )) -ge "$stall_limit_ms" ]; then
    stalled=1
    echo "heat-guard.sh: STALL: running for over $(( STALL_FACTOR * expect )) s (3 x --expect $expect); terminating" >&2
    kill -TERM -- "-$child" 2>/dev/null
    grace_end=$(( now + KILL_GRACE_SECONDS * 1000 ))
  fi
  if [ "$stalled" -eq 1 ] && [ "$now" -ge "${grace_end:-0}" ]; then
    kill -KILL -- "-$child" 2>/dev/null
  fi
  sleep 0.25
done
wait "$child"
rc=$?
end_ms=$(now_ms)
sample

# --- report ----------------------------------------------------------------------------
fmt_s() { awk -v ms="$1" 'BEGIN { printf "%.1f", ms / 1000 }'; }
{
  echo "heat-guard.sh: report"
  echo "  command  : $*"
  echo "  duration : $(fmt_s $(( end_ms - start_ms ))) s (waited $(fmt_s "$waited_ms") s before starting)"
  echo "  Tctl     : start ${start_tctl} C, peak ${peak_tctl} C (sampled every 3 s, so a short peak can be missed)"
  echo "  load1    : ${start_load1} at start"
  if [ "$unreadable" -gt 0 ]; then
    echo "  Tctl     : $unreadable sample(s) could not be read during the run; the peak is a lower bound"
  fi
  if [ "$peak_t10" -ge "$PAUSE_AT_T10" ]; then
    echo "  CROSSED 85 C: yes (peak ${peak_tctl} C). The guard did not pause the command, by design; the next run waits for < 70 C."
  else
    echo "  CROSSED 85 C: no"
  fi
  [ -n "$signalled" ] && echo "  signal   : received SIG$signalled and forwarded it to the command"
  if [ "$stalled" -eq 1 ]; then
    echo "  STALLED  : killed after exceeding 3 x --expect ($expect s); exiting 124"
  else
    echo "  exit     : $rc"
  fi
} >&2

[ "$stalled" -eq 1 ] && exit 124
exit "$rc"
