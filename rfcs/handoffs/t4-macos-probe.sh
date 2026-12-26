#!/usr/bin/env bash
# RFC-083 T4, slice B (review 766): the macOS measurement. VERIFICATION SCAFFOLDING, not the product.
#
# usage: rfcs/handoffs/t4-macos-probe.sh <path-to-t4_probe> <output-directory>
#
# What it measures (the doc of `crates/tekstide/examples/t4_probe.rs` says why): whether `iced`'s
# `system::theme_changes()` fires when the macOS appearance goes from light to dark while the program's
# theme function returns a `Theme` (`some`, what Tekstide does) and while it returns none (`none`).
#
# A third variant, `own` (review 769, slice E step 1): the program's theme is its own type whose `mode()` is
# `Mode::None`, and the function returns `Some` of it. It is run exactly as `none` is.
#
# For each of `some`, `none` and `own`:
#   1. start light: `defaults delete -g AppleInterfaceStyle` and `osascript` `set dark mode to false`, then
#      read both the stored value and the live one (`get dark mode`) and say them;
#   2. start the probe and read the startup mode from its first `system::theme()` line;
#   3. switch to dark with `defaults write -g AppleInterfaceStyle Dark`, and wait up to 10 s for a
#      `theme_changes()` line;
#   4. if that showed nothing: put the appearance back to light, wait, and switch with `osascript`
#      (`tell application "System Events" to tell appearance preferences to set dark mode to true`), and
#      wait up to 10 s again;
#   5. say which method worked (`defaults`, `osascript` or `neither`) and after how many milliseconds.
#
# A further case, `some-dark` (review 768): the `some` probe **started with the live mode dark**. It must read
# `Dark` at startup; that measures the *at start* claim in the direction the first two did not. It switches
# nothing and says whether the startup read was `Dark`.
#
# Two further cases, `own-pinned` and `own-unpinned` (review 769, round 2): the program's own theme type with a
# mode that can change while it runs. By reading `winit`, a window **pinned** to a mode ignores the system's
# change, and after the unpin it sends no event when the system's mode equals the one that was pinned, so
# `iced`'s cached answer stays stale. For each: start light; the probe's theme is pinned dark (`own-pinned`)
# or `Mode::None` throughout (`own-unpinned`, the control); switch the system to dark with `osascript`; wait
# 3 s; create the unpin file (the probe then makes its mode `Mode::None`, and 10 s later asks
# `system::theme()` again); wait 13 s. It says every `theme_changes()` line before the unpin and after it,
# and the late answer. The reading predicts, for `own-pinned`: no line, ever, and `Light` as the late answer.
#
# It is meant for a disposable runner (it changes the machine's appearance and puts it back to light at the
# end). Every external command that could wait for a permission prompt (`osascript`) is bounded. It writes,
# into the output directory: `probe-<variant>.log` (the probe's own output), `<variant>-<step>.txt` notes,
# `summary.txt` (one line per variant: the result, and what to read) and `summary.md` (the same, for the
# job summary). It exits 0 whatever it measured: it reports, it does not judge.
set -u

PROBE=${1:?usage: t4-macos-probe.sh <path-to-t4_probe> <output-directory>}
OUT=${2:?usage: t4-macos-probe.sh <path-to-t4_probe> <output-directory>}
mkdir -p "$OUT"
SUMMARY="$OUT/summary.txt"
: >"$SUMMARY"

DARK_OSA='tell application "System Events" to tell appearance preferences to set dark mode to true'
LIGHT_OSA='tell application "System Events" to tell appearance preferences to set dark mode to false'
GET_OSA='tell application "System Events" to tell appearance preferences to get dark mode'

note() { printf '%s\n' "$*" | tee -a "$SUMMARY"; }

now_us() { python3 -I -c 'import time; print(int(time.time() * 1e6))'; }

# bounded SECONDS command...: runs the command, kills it if it is still running after SECONDS, returns its
# status, or 124 when it was killed.
bounded() {
  local secs=$1
  shift
  "$@" >/dev/null 2>&1 &
  local pid=$!
  local waited=0
  while kill -0 "$pid" 2>/dev/null; do
    if [ "$waited" -ge $((secs * 5)) ]; then
      kill "$pid" 2>/dev/null
      sleep 0.2
      kill -9 "$pid" 2>/dev/null
      wait "$pid" 2>/dev/null
      return 124
    fi
    sleep 0.2
    waited=$((waited + 1))
  done
  wait "$pid"
}

# What is stored (`defaults`), which is NOT what is live: review 766's first run showed that `osascript`'s
# switch to dark left the live appearance dark while the stored value, once deleted, read as unset.
stored() { defaults read -g AppleInterfaceStyle 2>/dev/null || echo "unset(light)"; }

# What the system says is live: `true`, `false`, or `unknown(...)` (a refused permission, a timeout).
live_dark() {
  local file="$OUT/.live" value
  : >"$file"
  bounded 15 sh -c "osascript -e '$GET_OSA' >'$file' 2>&1"
  value=$(tr -d '\n' <"$file")
  case "$value" in
    true | false) echo "$value" ;;
    *) echo "unknown($value)" ;;
  esac
}

appearance() { echo "stored=$(stored) live_dark=$(live_dark)"; }

# Light again, stored AND live: the stored value is deleted, and the live appearance is set with
# `osascript` (always, not only when the stored value looks dark).
make_light() {
  defaults delete -g AppleInterfaceStyle 2>/dev/null
  bounded 20 osascript -e "$LIGHT_OSA"
  sleep 2
}

# changes_after FILE LINES SECONDS: waits up to SECONDS for a `theme_changes()` line beyond line LINES of the
# probe's log; prints the first such line, or nothing.
changes_after() {
  local file=$1 mark=$2 secs=$3 waited=0 line
  while [ "$waited" -lt $((secs * 10)) ]; do
    line=$(tail -n +$((mark + 1)) "$file" 2>/dev/null | grep 'theme_changes()' | head -1)
    if [ -n "$line" ]; then
      printf '%s\n' "$line"
      return 0
    fi
    sleep 0.1
    waited=$((waited + 1))
  done
  return 1
}

line_count() { wc -l <"$1" | tr -d ' '; }

# wall_of LINE: the `wall=` microseconds of a probe line.
wall_of() {
  local wall
  wall=$(printf '%s\n' "$1" | sed -n 's/.*wall=\([0-9]*\).*/\1/p')
  echo "${wall:-0}"
}

snap() { bounded 15 screencapture -x "$OUT/$1.png"; }

{
  echo "sw_vers:"
  sw_vers 2>&1
  echo "probe: $PROBE"
  shasum -a 256 "$PROBE" 2>&1
  echo "appearance now: $(appearance)"
} >"$OUT/environment.txt" 2>&1
cat "$OUT/environment.txt"

for VARIANT in some none own; do
  LOG="$OUT/probe-$VARIANT.log"
  case "$VARIANT" in
    some) WHAT='the theme function returns Some(Theme)' ;;
    none) WHAT='the theme function returns None' ;;
    own) WHAT='the program has its own theme type, whose mode() is Mode::None' ;;
  esac
  note "== variant: $VARIANT ($WHAT)"
  make_light
  note "start: appearance=$(appearance)"

  T4_PROBE_THEME=$VARIANT T4_PROBE_SECS=60 "$PROBE" >"$LOG" 2>&1 &
  PID=$!

  # The startup mode: the first `system::theme()` line, within 20 s.
  STARTUP=""
  for _ in $(seq 1 200); do
    STARTUP=$(grep 'system::theme()' "$LOG" 2>/dev/null | head -1)
    [ -n "$STARTUP" ] && break
    kill -0 "$PID" 2>/dev/null || break
    sleep 0.1
  done
  if [ -z "$STARTUP" ]; then
    note "result: the probe printed no system::theme() line within 20 s (is it running? exit: see $LOG)"
    kill "$PID" 2>/dev/null
    wait "$PID" 2>/dev/null
    note "variant=$VARIANT startup=none method=none event=none"
    continue
  fi
  note "startup: ${STARTUP#*system::theme() } (read from: $STARTUP)"
  sleep 2
  snap "$VARIANT-1-startup"

  WORKED="neither"
  EVENT="none"
  DELTA="none"

  # Method 1: defaults.
  MARK=$(line_count "$LOG")
  T0=$(now_us)
  defaults write -g AppleInterfaceStyle Dark
  note "method 1 (defaults write -g AppleInterfaceStyle Dark): appearance now=$(appearance)"
  if LINE=$(changes_after "$LOG" "$MARK" 10); then
    WORKED="defaults"
    EVENT=$LINE
    DELTA=$((($(wall_of "$LINE") - T0) / 1000))
    note "method 1: a theme_changes() line arrived: $LINE (about ${DELTA} ms after the write)"
  else
    note "method 1: no theme_changes() line within 10 s"
  fi
  sleep 1
  snap "$VARIANT-2-after-defaults"

  # Method 2, only if method 1 showed nothing: back to light first, so that the switch is a real change.
  if [ "$WORKED" = "neither" ]; then
    make_light
    note "between: back to light, appearance=$(appearance)"
    sleep 2
    MARK=$(line_count "$LOG")
    T0=$(now_us)
    bounded 20 osascript -e "$DARK_OSA"
    OSA=$?
    note "method 2 (osascript set dark mode to true): exit=$OSA (124 = killed after 20 s), appearance now=$(appearance)"
    if LINE=$(changes_after "$LOG" "$MARK" 10); then
      WORKED="osascript"
      EVENT=$LINE
      DELTA=$((($(wall_of "$LINE") - T0) / 1000))
      note "method 2: a theme_changes() line arrived: $LINE (about ${DELTA} ms after the call)"
    else
      note "method 2: no theme_changes() line within 10 s"
    fi
    sleep 1
    snap "$VARIANT-3-after-osascript"
  fi

  kill "$PID" 2>/dev/null
  wait "$PID" 2>/dev/null
  note "variant=$VARIANT startup=${STARTUP#*system::theme() } method=$WORKED delay_ms=$DELTA event=[$EVENT]"
  note "all theme_changes() lines in $LOG: $(grep -c 'theme_changes()' "$LOG")"
done

# The third case: `some`, started dark.
note "== variant: some-dark (the theme function returns Some(Theme); the live mode is dark at start)"
make_light
defaults write -g AppleInterfaceStyle Dark
bounded 20 osascript -e "$DARK_OSA"
sleep 3
note "start: appearance=$(appearance)"
LOG="$OUT/probe-some-dark.log"
T4_PROBE_THEME=some T4_PROBE_SECS=30 "$PROBE" >"$LOG" 2>&1 &
PID=$!
STARTUP=""
for _ in $(seq 1 200); do
  STARTUP=$(grep 'system::theme()' "$LOG" 2>/dev/null | head -1)
  [ -n "$STARTUP" ] && break
  kill -0 "$PID" 2>/dev/null || break
  sleep 0.1
done
if [ -z "$STARTUP" ]; then
  note "variant=some-dark startup=none expected=Dark match=no (no system::theme() line within 20 s)"
else
  READ=${STARTUP#*system::theme() }
  MATCH=no
  [ "$READ" = Dark ] && MATCH=yes
  note "startup: $READ (read from: $STARTUP)"
  note "variant=some-dark startup=$READ expected=Dark match=$MATCH"
fi
sleep 2
snap "some-dark-1-startup"
kill "$PID" 2>/dev/null
wait "$PID" 2>/dev/null

# The pinned/unpinned cases (review 769, round 2).
unpin_case() {
  local V=$1 WHAT=$2
  note "== variant: $V ($WHAT)"
  make_light
  note "start: appearance=$(appearance)"
  local LOG="$OUT/probe-$V.log" FILE="$OUT/unpin-$V.flag"
  rm -f "$FILE"
  T4_PROBE_THEME=$V T4_PROBE_UNPIN_FILE=$FILE T4_PROBE_SECS=80 "$PROBE" >"$LOG" 2>&1 &
  local PID=$!
  local STARTUP=""
  for _ in $(seq 1 200); do
    STARTUP=$(grep 'system::theme()' "$LOG" 2>/dev/null | head -1)
    [ -n "$STARTUP" ] && break
    kill -0 "$PID" 2>/dev/null || break
    sleep 0.1
  done
  if [ -z "$STARTUP" ]; then
    note "variant=$V startup=none before_unpin=none after_unpin=none later=none (no system::theme() line within 20 s)"
    kill "$PID" 2>/dev/null
    wait "$PID" 2>/dev/null
    return
  fi
  note "startup: ${STARTUP#*system::theme() } (read from: $STARTUP)"
  sleep 4
  local MARK
  MARK=$(line_count "$LOG")
  bounded 20 osascript -e "$DARK_OSA"
  note "osascript set dark mode to true: exit=$?, appearance now=$(appearance)"
  sleep 3
  local BEFORE
  BEFORE=$(tail -n +$((MARK + 1)) "$LOG" | grep 'theme_changes()' | sed 's/.*theme_changes() //' | tr '\n' ',' | sed 's/,$//')
  note "theme_changes() lines in the 3 s with the window as the program had it: ${BEFORE:-none}"
  snap "$V-1-before-unpin"
  MARK=$(line_count "$LOG")
  : >"$FILE"
  note "unpin file created: the program's mode goes to None (own-unpinned: it was None already)"
  sleep 13
  snap "$V-2-after-unpin"
  local AFTER LATER
  AFTER=$(tail -n +$((MARK + 1)) "$LOG" | grep 'theme_changes()' | sed 's/.*theme_changes() //' | tr '\n' ',' | sed 's/,$//')
  LATER=$(grep '10s-after-unpin' "$LOG" | head -1 | sed 's/.*10s-after-unpin //')
  note "theme_changes() lines in the 13 s after the unpin: ${AFTER:-none}"
  note "system::theme() asked 10 s after the unpin: ${LATER:-none}"
  note "appearance at the end: $(appearance)"
  kill "$PID" 2>/dev/null
  wait "$PID" 2>/dev/null
  note "variant=$V startup=${STARTUP#*system::theme() } before_unpin=${BEFORE:-none} after_unpin=${AFTER:-none} later=${LATER:-none} live_dark=$(live_dark)"
}

unpin_case own-pinned 'the program pins its window dark, then its mode goes to None'
unpin_case own-unpinned 'the control: the program'"'"'s mode is None throughout'

make_light
note "== end: appearance put back to $(appearance)"

# The probes' own output goes into the job's log too, so it can be read without fetching the artifact.
for VARIANT in some none own some-dark own-pinned own-unpinned; do
  echo "----- probe-$VARIANT.log -----"
  cat "$OUT/probe-$VARIANT.log" 2>/dev/null
done

{
  echo '### RFC-083 T4 macOS probe (advisory)'
  echo
  echo '```'
  grep -E '^(variant=|== variant)' "$SUMMARY"
  echo '```'
  echo
  echo 'The reading is confirmed if `some` shows no change and `none` shows one; `own` shows whether a program theme of mode None hears it as `none` does. `own-pinned`: a window pinned dark, the system goes dark, then the window is unpinned; the reading predicts no `theme_changes()` line and a late `system::theme()` of `Light`; `own-unpinned` is its control.'
} >"$OUT/summary.md"
exit 0
