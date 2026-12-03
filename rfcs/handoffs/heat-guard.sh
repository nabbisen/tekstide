#!/usr/bin/env bash
# Heat guard: waits, throttles, watches and reports around one heavy local command.
#
#   rfcs/handoffs/heat-guard.sh [--max-wait SECONDS] [--jobs N] [--expect SECONDS]
#                               [--pause-on-heat] -- <command...>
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
# "Any other cargo" means ANY: an editor's background `cargo check` makes the guard wait too.
# That is the one-heavy-run rule working, not a fault. The command is run directly, not through
# a shell, so a caller who wants `FOO=1 cmd` writes `env FOO=1 cmd`.
#
# THROTTLE: the command runs at niceness 19 and under `ionice -c 3`, with CARGO_BUILD_JOBS and
# RUST_TEST_THREADS both set to --jobs (default 8; at most half the cores, i.e. 16 here).
# 8 is the default because `--test-threads=16` alone crossed 85 C from a 65 C start on
# 2026-12-01 (review 720). The guard SETS both variables, so an exported larger value in the
# caller's environment does not get through. What it cannot do is stop the command's own
# arguments (`-j 32`, `--test-threads=32`) from overriding them; do not pass those.
# NICENESS IS ABSOLUTE 19: the rules ask for the lowest scheduling priority the OS offers, and
# on Linux that is a niceness of 19. `nice -n 19` alone is RELATIVE (it adds 19 to the caller's
# own niceness), so from a shell already at -4 it lands at 15 (review 722). The guard therefore
# asks for `nice -n $(( 19 - <the caller's niceness> ))`, which lands on 19 whatever the caller
# runs at, and the report states the niceness it OBSERVED on the running command.
#
# KNOWN LIMIT, found 2026-12-02 on this machine: `ananicy-cpp` (a system daemon on this
# CachyOS install) RE-NICES processes by their name, within about a second of their start.
# A command whose process is named `bash` is put back to -4 (rule type "Doc-View"). Measured
# here: processes named `cargo`, `rustc` and an unnamed-in-the-rules `sleepy` stay at 19; a
# `bash` goes 19 -> -4, measured at about 0.3 s in some runs and not within 1.5 s in others
# (its config has check_freq = 15, so a reset can come up to ~15 s later). So do not use
# `bash -c ...` as the wrapped command when the niceness matters (use `sh -c` or the real
# tool). The guard reads the niceness once, 2 s after the start (review 722), and says so; it
# cannot see a later reset, and a command that ends within 2 s reports "not observed".
#
# WATCH, DO NOT FREEZE (the default): while the command runs, Tctl is sampled every 3 s. By
# default the guard does NOT SIGSTOP (or otherwise pause) the command when it crosses 85 C.
# Many of this suite's tests are timing-bound (PTY polls, socket tests); freezing them mid-run
# produces false reds, and the flake register would then record the guard's own effect as a
# flake. So by default the guard pauses between commands, not inside one: a crossing is stated
# in the report, and the next run through the guard waits for under 70 C again, as every run
# does. NEVER make a mid-run pause the default.
#
# --pause-on-heat (OFF by default; review 722) is the opt-in for commands that run NO tests:
# `cargo build`, `cargo build --release`, `cargo clippy`, `cargo doc`, the measurement
# harness's builds. Those run for minutes and, without it, could sit above 85 C until they
# finish. With it, the guard SIGSTOPs the command's process group when Tctl reaches 85 C,
# keeps sampling, and SIGCONTs it when Tctl is under 70 C. The report gives the number of
# pauses and the total time paused. Do NOT use it with `cargo test` or anything that runs
# tests, for the reason above. Details that matter:
#   - the --expect stall clock counts RUNNING time only, so a long cool-down is not a stall;
#   - on INT/TERM/HUP, or a stall kill, a paused group is continued (a stopped process does
#     not act on SIGTERM) and no further pause is made;
#   - if Tctl becomes unreadable while paused the group is continued, not left stopped for
#     good (the guard has then lost its protection, and the report says so);
#   - if the guard itself is killed with SIGKILL it cannot continue a paused group. Run
#     `kill -CONT -- -<pgid>` by hand.
#
# TCTL, ONLY: the temperature is `Tctl` of the k10temp chip, from `sensors`. Never Tccd1 /
# Tccd2 and never an average: the two dies differ by about 40 C on this machine, measured at
# the same moment. If Tctl cannot be read the guard REFUSES (exit 2); it does not guess.
#
# STALL: --expect SECONDS is optional. If the command RUNS (not counting any time paused by
# --pause-on-heat) for longer than three times that, the guard terminates it (its whole process group: TERM, then KILL after 10 s), reports a
# stall, and exits 124. This is the rules' "stop what stalls".
#
# REPORT, on stderr, on exit: duration, time spent waiting, the observed niceness, starting
# and peak Tctl, starting load1, whether 85 C was crossed, and the pause count with
# --pause-on-heat. The command's stdout/stderr pass through untouched.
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
paused=0

PAUSE_AT_T10=850      # 85.0 C, in tenths: a run that reaches this is reported (and paused, with --pause-on-heat)
RESUME_BELOW_T10=700  # 70.0 C, in tenths: a run may start only below this
DEFAULT_JOBS=8
SAMPLE_EVERY_MS=3000
POLL_SECONDS=5
STALL_FACTOR=3
KILL_GRACE_SECONDS=10

usage() {
  cat >&2 <<'USAGE'
usage: heat-guard.sh [--max-wait SECONDS] [--jobs N] [--expect SECONDS] [--pause-on-heat] -- <command...>

  --max-wait SECONDS  give up waiting to start after this long (default 2700, exit 3)
  --jobs N            CARGO_BUILD_JOBS and RUST_TEST_THREADS (default 8; at most half the cores)
  --expect SECONDS    kill the command if it RUNS for more than 3x this (reports a stall, exit 124)
  --pause-on-heat     SIGSTOP the command at Tctl >= 85 C, SIGCONT under 70 C. Builds, clippy, doc
                      only; NEVER with cargo test (timing-bound tests give false reds when frozen)

Waits for Tctl < 70 C, load1 <= half the cores and no other cargo process (any, including an
editor's); runs the command at niceness 19 / ionice -c 3; samples Tctl every 3 s (pauses the
command only with --pause-on-heat); reports. Refuses (exit 2) if Tctl cannot be read.
The command is not run through a shell: write `env FOO=1 cmd`, not `FOO=1 cmd`.
USAGE
}

refuse() { echo "heat-guard.sh: refusing: $1" >&2; exit 2; }
refuse_usage() { echo "heat-guard.sh: $1" >&2; usage; exit 2; }

is_uint() { case $1 in ''|*[!0-9]*) return 1;; esac; return 0; }

# --- arguments ------------------------------------------------------------------------
max_wait=2700
jobs=$DEFAULT_JOBS
expect=
pause_on_heat=0
while [ $# -gt 0 ]; do
  case $1 in
    --) shift; break;;
    -h|--help) usage; exit 0;;
    --pause-on-heat) pause_on_heat=1; shift;;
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
for tool in sensors pgrep nice ionice nproc awk sleep paste ps tr; do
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
cand_key=
cand_count=0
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
  # Say it when WHICH condition blocks changes (not when a number moves), once the new set has
  # held for two polls in a row (Tctl hovering around 70 C otherwise flips it every poll and
  # prints a line each time; review 722), and at least once a minute while nothing changes.
  # The first message is immediate.
  if [ "$key" = "$cand_key" ]; then cand_count=$(( cand_count + 1 )); else cand_key=$key; cand_count=1; fi
  if [ "$last_said_ms" -eq 0 ] \
     || { [ "$key" != "$last_said" ] && [ "$cand_count" -ge 2 ]; } \
     || [ $(( now - last_said_ms )) -ge 60000 ]; then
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
unreadable_while_paused=0
pauses=0
paused_ms=0
pause_began_ms=0

# --pause-on-heat only. Pausing is refused once a signal or a stall kill is under way, or a
# paused command would be stopped again straight after being told to terminate.
pause_group() {
  kill -0 "$child" 2>/dev/null || return 0
  kill -STOP -- "-$child" 2>/dev/null
  paused=1
  pause_began_ms=$(now_ms)
  pauses=$(( pauses + 1 ))
}
resume_group() {
  kill -CONT -- "-$child" 2>/dev/null
  paused_ms=$(( paused_ms + $(now_ms) - pause_began_ms ))
  paused=0
}
may_pause() { [ "$pause_on_heat" -eq 1 ] && [ "$stalled" -eq 0 ] && [ -z "$signalled" ]; }

sample() {
  local t t10
  if t=$(read_tctl); then
    t10=$(tenths "$t")
    if [ "$t10" -gt "$peak_t10" ]; then peak_t10=$t10; peak_tctl=$t; fi
    if may_pause; then
      if [ "$paused" -eq 0 ] && [ "$t10" -ge "$PAUSE_AT_T10" ]; then
        pause_group
      elif [ "$paused" -eq 1 ] && [ "$t10" -lt "$RESUME_BELOW_T10" ]; then
        resume_group
      fi
    fi
  else
    unreadable=$(( unreadable + 1 ))
    if [ "$paused" -eq 1 ]; then
      # Fail open: never leave a command stopped for good because the sensor went away.
      resume_group
      unreadable_while_paused=$(( unreadable_while_paused + 1 ))
    fi
  fi
}

export CARGO_BUILD_JOBS=$jobs RUST_TEST_THREADS=$jobs
stalled=0
signalled=
child=
forward() {
  signalled=$1
  if [ -n "$child" ]; then
    kill -"$1" -- "-$child" 2>/dev/null
    # A stopped process does not act on a signal until it is continued.
    [ "$paused" -eq 1 ] && resume_group
  fi
}
trap 'forward INT' INT
trap 'forward TERM' TERM
trap 'forward HUP' HUP
# If the guard exits while the command is stopped (not by SIGKILL, which cannot be trapped),
# continue it rather than leave it stopped.
trap '[ "$paused" -eq 1 ] && [ -n "$child" ] && kill -CONT -- "-$child" 2>/dev/null' EXIT

# Absolute niceness 19: `nice -n N` ADDS N to the niceness this process has, so ask for the
# difference. It is read HERE, just before the launch, not at the start of the script: on this
# machine ananicy-cpp can change the guard's own niceness (the guard is a process named `bash`)
# at any moment, and a value read before a long wait could be stale.
cur_nice=$(nice) || refuse "cannot read the current niceness"
case ${cur_nice#-} in ''|*[!0-9]*) refuse "unexpected niceness '$cur_nice'";; esac
nice_inc=$(( 19 - cur_nice ))
[ "$nice_inc" -ge 0 ] || nice_inc=0
echo "heat-guard.sh: starting (Tctl ${start_tctl} C, load1 ${start_load1}, jobs/threads ${jobs}, niceness 19 via nice -n ${nice_inc} from the caller's ${cur_nice}, ionice -c 3, pause-on-heat $([ "$pause_on_heat" -eq 1 ] && echo on || echo off)): $*" >&2
# Job control only so the command gets its own process group (pgid == pid); see the header.
set -m
nice -n "$nice_inc" ionice -c 3 "$@" <&0 &
child=$!
set +m

stall_limit_ms=
[ -n "$expect" ] && stall_limit_ms=$(( expect * STALL_FACTOR * 1000 ))
last_sample_ms=$start_ms
seen_nice=
while kill -0 "$child" 2>/dev/null; do
  now=$(now_ms)
  if [ $(( now - last_sample_ms )) -ge "$SAMPLE_EVERY_MS" ]; then
    sample
    last_sample_ms=$now
  fi
  # Observe the niceness the command really has, once nice has exec'd it (not before).
  if [ -z "$seen_nice" ] && [ $(( now - start_ms )) -ge 2000 ]; then
    seen_nice=$(ps -o ni= -p "$child" 2>/dev/null | tr -d ' ')
    if [ -n "$seen_nice" ] && [ "$seen_nice" != 19 ]; then
      echo "heat-guard.sh: WARNING: the command's niceness is $seen_nice, not 19" >&2
    fi
  fi
  # The stall clock counts RUNNING time only: not the time spent paused by --pause-on-heat.
  running_ms=$(( now - start_ms - paused_ms ))
  [ "$paused" -eq 1 ] && running_ms=$(( running_ms - (now - pause_began_ms) ))
  if [ -n "$stall_limit_ms" ] && [ "$stalled" -eq 0 ] && [ "$running_ms" -ge "$stall_limit_ms" ]; then
    stalled=1
    echo "heat-guard.sh: STALL: running (not counting time paused) for over $(( STALL_FACTOR * expect )) s (3 x --expect $expect); terminating" >&2
    kill -TERM -- "-$child" 2>/dev/null
    [ "$paused" -eq 1 ] && resume_group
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
# A command killed from outside while stopped: close the pause's accounting.
if [ "$paused" -eq 1 ]; then paused_ms=$(( paused_ms + end_ms - pause_began_ms )); paused=0; fi

# --- report ----------------------------------------------------------------------------
fmt_s() { awk -v ms="$1" 'BEGIN { printf "%.1f", ms / 1000 }'; }
{
  echo "heat-guard.sh: report"
  echo "  command  : $*"
  echo "  duration : $(fmt_s $(( end_ms - start_ms ))) s (waited $(fmt_s "$waited_ms") s before starting)"
  if [ -n "$seen_nice" ]; then
    echo "  niceness : $seen_nice (observed on the running command 2 s after its start)"
  else
    echo "  niceness : not observed (the command ended within 2 s); requested nice -n $nice_inc from $cur_nice"
  fi
  if [ "$pause_on_heat" -eq 1 ]; then
    echo "  pausing  : on: $pauses pause(s), $(fmt_s "$paused_ms") s paused in total (of the duration above)"
    if [ "$unreadable_while_paused" -gt 0 ]; then
      echo "  pausing  : $unreadable_while_paused pause(s) ended early because Tctl could not be read"
    fi
  else
    echo "  pausing  : off (the default)"
  fi
  echo "  Tctl     : start ${start_tctl} C, peak ${peak_tctl} C (sampled every 3 s, so a short peak can be missed)"
  echo "  load1    : ${start_load1} at start"
  if [ "$unreadable" -gt 0 ]; then
    echo "  Tctl     : $unreadable sample(s) could not be read during the run; the peak is a lower bound"
  fi
  if [ "$peak_t10" -ge "$PAUSE_AT_T10" ]; then
    if [ "$pause_on_heat" -eq 1 ] && [ "$pauses" -gt 0 ]; then
      echo "  CROSSED 85 C: yes (peak ${peak_tctl} C), paused as above; the next run waits for < 70 C."
    elif [ "$pause_on_heat" -eq 1 ]; then
      # A hot reading pauses a running command, so with no pause there was none to pause (review 725).
      if [ -n "$signalled" ] || [ "$stalled" -eq 1 ]; then
        why="pausing is off once a signal or a stall kill is under way"
      else
        why="the command ended before the sample that read it"
      fi
      echo "  CROSSED 85 C: yes (peak ${peak_tctl} C), but NOTHING WAS PAUSED: $why. The next run waits for < 70 C."
    else
      echo "  CROSSED 85 C: yes (peak ${peak_tctl} C). The guard did not pause the command, by design; the next run waits for < 70 C."
    fi
  else
    echo "  CROSSED 85 C: no"
  fi
  [ -n "$signalled" ] && echo "  signal   : received SIG$signalled and forwarded it to the command"
  if [ "$stalled" -eq 1 ]; then
    echo "  STALLED  : killed after running (not paused) for over 3 x --expect ($expect s); exiting 124"
  else
    echo "  exit     : $rc"
  fi
} >&2

[ "$stalled" -eq 1 ] && exit 124
exit "$rc"
