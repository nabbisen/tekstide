//! PR-017-C tests. Rendering correctness is tested directly against a
//! bare `Term`/`Processor` (no PTY, no filter) -- the filter's own P1-P4
//! properties are PR-017-B's corpus (`filter::tests`), re-run here
//! against this crate's real `Processor::advance` call site by
//! [`a_launched_pane_renders_real_pty_output_end_to_end`] (the accept
//! path) and [`a_launched_pane_blocks_a_disallowed_sequence_at_the_real_call_site`]
//! (the block path). What this file adds beyond that re-enumeration is
//! specific to the pane: rendering fidelity and the scrollback bound.

use std::path::PathBuf;
use std::time::Duration;

use alacritty_terminal::event::VoidListener;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::term::Term;
use alacritty_terminal::vte::ansi::{Processor, StdSyncHandler};

use tekstide_core::project::root::{SymlinkPolicy, ValidProjectRoot};
use tekstide_core::project::{ProjectId, ProjectSession};

use super::{
    COLS, MIN_COLS, MIN_ROWS, PaneSize, ROWS, SCROLLBACK_LINES, TerminalPane, pane_config,
};

fn feed(term: &mut Term<VoidListener>, bytes: &[u8]) {
    let mut processor = Processor::<StdSyncHandler>::new();
    processor.advance(term, bytes);
}

/// Full grid-plus-cursor snapshot, matching PR-017-B's own corpus
/// standard ("compare full state against a pristine baseline", not
/// marker presence on one line): every row's coloured runs, plus the
/// cursor position, serialized so a regression anywhere in the grid --
/// not just the row a narrower test happened to check -- shows up as a
/// diff.
fn snapshot(term: &Term<VoidListener>, row_count: usize) -> String {
    let rows = super::grid_colors::styled_rows(term, row_count);
    let cursor = term.renderable_content().cursor.point;
    let mut out = String::new();
    for (index, runs) in rows.iter().enumerate() {
        out.push_str(&format!("{index:02}: {runs:?}\n"));
    }
    out.push_str(&format!("cursor: {cursor:?}\n"));
    out
}

#[test]
fn renders_full_grid_plus_cursor_snapshot_for_known_output() {
    let mut term = Term::new(
        pane_config(),
        &PaneSize {
            rows: ROWS,
            cols: COLS,
        },
        VoidListener,
    );
    feed(
        &mut term,
        b"Tekstide terminal pane\r\n\x1b[32mgreen text\x1b[0m\r\n",
    );

    // Every unwritten cell in a row is a real, present blank cell (a
    // space character, default foreground) rather than absent -- the
    // grid is always COLS wide. Row 0's written text shares the
    // default foreground, so it merges with its trailing padding into
    // one run; row 1's green text does not, so it stays a separate run
    // from its own trailing padding. Not a rendering bug -- the true
    // shape of `alacritty_terminal`'s grid, captured as the baseline
    // rather than assumed away.
    let default_fg = [0.85_f32, 0.85, 0.85];
    let full_row = format!("{:?}", (" ".repeat(COLS), default_fg));
    let row0 = format!(
        "{:?}",
        (
            format!("Tekstide terminal pane{}", " ".repeat(COLS - 22)),
            default_fg
        )
    );
    let row1_tail = format!("{:?}", (" ".repeat(COLS - 10), default_fg));
    let actual = snapshot(&term, ROWS);
    let mut expected =
        format!("00: [{row0}]\n01: [(\"green text\", [0.0, 0.75, 0.0]), {row1_tail}]\n");
    for row in 2..ROWS {
        expected.push_str(&format!("{row:02}: [{full_row}]\n"));
    }
    expected.push_str("cursor: Point { line: Line(2), column: Column(0) }\n");

    assert_eq!(
        actual, expected,
        "grid-plus-cursor state diverged from the pristine baseline; \
         a change anywhere in the 24 rows or the cursor position must \
         update this baseline deliberately, not be caught by accident"
    );
}

#[test]
fn bounded_scrollback_holds_under_sustained_output() {
    let mut narrow = Term::new(
        pane_config(),
        &PaneSize {
            rows: ROWS,
            cols: COLS,
        },
        VoidListener,
    );
    let mut wide_config = pane_config();
    wide_config.scrolling_history = SCROLLBACK_LINES * 2;
    let mut wide = Term::new(
        wide_config,
        &PaneSize {
            rows: ROWS,
            cols: COLS,
        },
        VoidListener,
    );

    // Must outgrow BOTH configured bounds, or the smaller one (narrow)
    // saturates while the larger one (wide) merely reflects the natural,
    // unclamped scroll count -- which would make the two asserts below
    // pass for the wrong reason (an under-full buffer, not a cap).
    let mut sustained = Vec::new();
    for line in 0..(SCROLLBACK_LINES * 2 + ROWS + 500) {
        sustained.extend_from_slice(format!("line {line:05}\r\n").as_bytes());
    }
    feed(&mut narrow, &sustained);
    feed(&mut wide, &sustained);

    assert_eq!(
        narrow.grid().total_lines(),
        ROWS + SCROLLBACK_LINES,
        "the configured bound, not an incidental number, must cap total_lines under sustained output"
    );
    assert_eq!(
        wide.grid().total_lines(),
        ROWS + SCROLLBACK_LINES * 2,
        "doubling the configured bound must double the retained total \
         -- proving the cap tracks the configured bound rather than an \
         unrelated fixed ceiling both terms would hit anyway"
    );
}

fn test_project(root: &std::path::Path) -> ProjectSession {
    let id = ProjectId::new_uuid();
    ProjectSession::new(
        id,
        ValidProjectRoot::for_test("terminal-pane-test", root, root),
    )
}

struct ScratchPane {
    root: std::path::PathBuf,
    pane: TerminalPane,
}

impl ScratchPane {
    fn launch() -> Self {
        let root = std::env::temp_dir().join(format!(
            "tekstide-terminal-pane-test-{:?}",
            std::thread::current().id()
        ));
        std::fs::create_dir_all(&root).expect("create scratch project root");
        let project = test_project(&root);
        let (pane, _session) = TerminalPane::launch(
            project.id().clone(),
            "test pane",
            root.clone(),
            PathBuf::from("/bin/sh"),
            SymlinkPolicy::AllowCanonicalTarget,
        )
        .expect("launch a plain shell for a real-PTY test");
        Self { root, pane }
    }

    fn rendered_text(&self) -> String {
        let (row_count, _cols) = self.pane.dimensions();
        super::grid_colors::styled_rows(&self.pane.term, row_count as usize)
            .into_iter()
            .flat_map(|runs| runs.into_iter().map(|(text, _)| text))
            .collect()
    }

    fn poll_until(&mut self, needle: &str) -> bool {
        for _ in 0..200 {
            self.pane.poll();
            if self.rendered_text().contains(needle) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        false
    }

    /// `test-process-leak.md` review 478's own diagnosis, the same shape fixed for the two
    /// backgrounded-job tests in `tekstide-core`'s `runtime::terminal::tests`: polling for a
    /// *substring*, then parsing in a separate step afterward, can return as soon as the
    /// marker's own echoed, unsubstituted command line appears (`printf '...:%s\n'
    /// "$(stty size)"` itself contains the literal marker text) -- before the real, numeric
    /// output line exists to parse. This polls the *parse* itself, so it keeps rendering more
    /// frames until a real value is extractable or the deadline passes.
    fn poll_until_parsed<T>(&mut self, mut parse: impl FnMut(&str) -> Option<T>) -> Option<T> {
        for _ in 0..200 {
            self.pane.poll();
            if let Some(value) = parse(&self.rendered_text()) {
                return Some(value);
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        None
    }

    /// Terminal resize handoff: each row's own text, *not* flattened
    /// across rows the way [`Self::rendered_text`] is -- needed to check
    /// where a real line actually wrapped, which
    /// [`Self::rendered_text`]'s row-boundary-erasing concatenation
    /// cannot show.
    fn row_texts(&self) -> Vec<String> {
        let (row_count, _cols) = self.pane.dimensions();
        super::grid_colors::styled_rows(&self.pane.term, row_count as usize)
            .into_iter()
            .map(|runs| runs.into_iter().map(|(text, _)| text).collect::<String>())
            .collect()
    }

    /// Terminal resize handoff: longest run of consecutive `needle`
    /// characters found within any single row -- the wrap-boundary
    /// proof. A run that spans a row boundary is, by construction, two
    /// separate runs (one per row), so this is exactly "how many
    /// contiguous columns did the emulator actually place before
    /// wrapping."
    fn longest_run_in_any_row(&self, needle: char) -> usize {
        self.row_texts()
            .iter()
            .flat_map(|row| row.split(|c| c != needle).map(str::len))
            .max()
            .unwrap_or(0)
    }
}

impl Drop for ScratchPane {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

#[test]
fn a_launched_pane_renders_real_pty_output_end_to_end() {
    let mut scratch = ScratchPane::launch();
    scratch.pane.write_input(b"printf 'PTY_MARKER_017C\\n'\n");

    assert!(
        scratch.poll_until("PTY_MARKER_017C"),
        "a real shell's real output, read through TerminalRuntime and advanced through \
         SecurityFilter, must reach the rendered grid -- this is TerminalPane's only production \
         Processor::advance call site, so this test is P1's re-enumeration against real code, \
         not just the test harness PR-017-B's own corpus used"
    );
}

/// P1/P2 re-enumerated against production code (review 144's requirement
/// for this slice): a disallowed sequence sent through the exact same
/// real PTY -> `poll()` -> `SecurityFilter` path as the test above must
/// have no effect. Private mode 1049 (switch to the alternate screen
/// buffer) is chosen deliberately over, say, OSC 0 (set title): title
/// text is stored in a `Term` field with no grid effect either way, so
/// blocking it can't be told apart from bypassing the filter entirely
/// by inspecting the grid -- a "test that cannot fail" for this
/// specific purpose. Switching screens genuinely does swap which grid
/// `renderable_content()` reads from, so it is real, observable proof
/// that the filter -- not just an accident of what OSC 0 touches -- is
/// interposed at this crate's actual call site.
///
/// The escape sequence is emitted by a real `printf`, not written
/// directly to the master: canonical-mode local echo reflects raw bytes
/// written to the PTY back out in `^X` caret notation (`ECHOCTL`), not
/// as the control bytes themselves, so directly-injected raw bytes
/// would never actually reach `Processor::advance` as a real CSI
/// sequence in either the filtered or bypassed case -- a `printf`'s
/// stdout is real process output, not echoed input, and is how the
/// marker test above already gets real bytes through `poll()`.
#[test]
fn a_launched_pane_blocks_a_disallowed_sequence_at_the_real_call_site() {
    let mut scratch = ScratchPane::launch();
    scratch
        .pane
        .write_input(b"printf 'PRIMARY_SCREEN_017C\\n'\n");
    assert!(
        scratch.poll_until("PRIMARY_SCREEN_017C"),
        "the marker must render before the alt-screen attempt, so its \
         later disappearance (if any) is attributable to that attempt"
    );

    // CSI ?1049h: DECSET, switch to the alternate screen buffer. If
    // forwarded, `renderable_content()` would now read a blank grid and
    // the marker above would vanish from the render.
    scratch.pane.write_input(b"printf '\\033[?1049h'\n");
    for _ in 0..20 {
        scratch.pane.poll();
        std::thread::sleep(Duration::from_millis(10));
    }

    let rendered = scratch.rendered_text();
    assert!(
        rendered.contains("PRIMARY_SCREEN_017C"),
        "switching to the alternate screen must be blocked at this crate's real call site -- \
         if the marker disappeared, the filter was bypassed and the grid actually swapped"
    );
}

/// Terminal resize handoff: parses `stty size`'s own real, kernel-
/// reported "ROWS COLS" (`TIOCGWINSZ` under the hood, the read-side
/// counterpart of the `TIOCSWINSZ` `resize_master` issues) out of
/// `rendered`, which is the *flattened* concatenation
/// [`ScratchPane::rendered_text`] returns -- every cell in a row is
/// present (blank cells are real space characters), so the two numbers
/// are followed immediately by that row's own trailing padding, not a
/// newline.
///
/// `marker` appears **twice**: once in the shell's own canonical-mode
/// echo of the literal command as typed (containing the literal `%s`,
/// not a real number), and once in the command's real output. Taking
/// the text after the *last* occurrence, not the first, is what skips
/// the echoed command and lands on the real printed numbers.
fn parse_stty_size_after(rendered: &str, marker: &str) -> Option<(u16, u16)> {
    let after = rendered.rsplit(marker).next()?;
    let mut tokens = after.split_whitespace();
    let rows: u16 = tokens.next()?.parse().ok()?;
    let cols: u16 = tokens.next()?.parse().ok()?;
    Some((rows, cols))
}

/// Terminal resize handoff review gate, item 1: **the three sizes
/// proven to agree after a resize, not asserted** -- checked
/// independently against three different sources, not three reads of
/// the same stored field:
///
/// 1. **The PTY**: a real child (`/bin/sh`) runs `stty size`, which
///    calls `TIOCGWINSZ` on its own controlling terminal -- the kernel's
///    own record of what `resize_master`'s `TIOCSWINSZ` set, read back
///    through a completely different code path than the one that wrote
///    it.
/// 2. **The emulator**: `alacritty_terminal::Term`'s own
///    `Dimensions::columns`/`screen_lines`, not this crate's stored
///    `rows`/`cols` -- `Term`'s internal grid state, asked directly.
/// 3. **The render path**: [`TerminalPane::dimensions`] (what
///    `grid_colors::view` actually renders at) and the real row count
///    [`ScratchPane::row_texts`] returns from `styled_rows`.
#[test]
fn resize_makes_the_pty_the_emulator_and_the_render_path_agree() {
    let mut scratch = ScratchPane::launch();
    scratch.pane.write_input(b"printf 'READY_017E\\n'\n");
    assert!(
        scratch.poll_until("READY_017E"),
        "the shell must be responsive before this test starts changing its terminal size out \
         from under it"
    );

    scratch
        .pane
        .resize(30, 55)
        .expect("resizing to a real, in-range grid must succeed");

    // 2. The emulator's own grid.
    assert_eq!(
        (
            alacritty_terminal::grid::Dimensions::screen_lines(&scratch.pane.term),
            alacritty_terminal::grid::Dimensions::columns(&scratch.pane.term)
        ),
        (30, 55),
        "Term::resize must have actually changed the emulator's own grid dimensions"
    );

    // 3. The render path: the pane's own stored dimensions, and the
    // real number of rows `styled_rows` renders.
    assert_eq!(
        scratch.pane.dimensions(),
        (30, 55),
        "the pane's stored dimensions -- what grid_colors::view renders at -- must match"
    );
    assert_eq!(
        scratch.row_texts().len(),
        30,
        "styled_rows must render exactly the new row count, not the launch-time default"
    );

    // 1. The PTY, read back through a real child process, a completely
    // different path than the one that wrote it.
    scratch
        .pane
        .write_input(b"printf 'RESIZE_CHECK_017E:%s\\n' \"$(stty size)\"\n");
    let (pty_rows, pty_cols) = scratch
        .poll_until_parsed(|rendered| parse_stty_size_after(rendered, "RESIZE_CHECK_017E:"))
        .expect(
            "the real child must observe and report its own resized PTY, as two \
             whitespace-separated numbers",
        );
    assert_eq!(
        (pty_rows, pty_cols),
        (30, 55),
        "the real PTY, queried by a real child process via TIOCGWINSZ, must report the same \
         size the emulator and the render path already agreed on"
    );
}

/// Terminal resize handoff review gate, item 2: **ablate it** -- update
/// one of the three (here, `Term`'s own grid, reached directly rather
/// than through [`TerminalPane::resize`]) without the others, and show
/// the specific divergence this slice's whole job is to prevent. If this
/// test ever started passing without the deliberate bypass below, it
/// would mean [`TerminalPane::resize`] had stopped being the only path
/// that changes `self.term`'s size -- which is exactly the bug class
/// this handoff exists to keep out.
#[test]
fn bypassing_terminalpane_resize_produces_the_exact_divergence_this_slice_prevents() {
    let mut scratch = ScratchPane::launch();

    // Deliberately reach `Term::resize` directly, bypassing
    // `TerminalPane::resize` -- production code has no path that does
    // this (see `TerminalPane::resize`'s own doc comment), so this is
    // the ablation, not a regression waiting to happen.
    scratch.pane.term.resize(PaneSize { rows: 10, cols: 15 });

    let term_dimensions = (
        alacritty_terminal::grid::Dimensions::screen_lines(&scratch.pane.term),
        alacritty_terminal::grid::Dimensions::columns(&scratch.pane.term),
    );
    let (stored_rows, stored_cols) = scratch.pane.dimensions();
    let stored_dimensions = (stored_rows as usize, stored_cols as usize);

    assert_eq!(
        term_dimensions,
        (10, 15),
        "the direct bypass must have actually changed Term's own grid"
    );
    assert_ne!(
        term_dimensions, stored_dimensions,
        "updating only Term, not through TerminalPane::resize, must produce a real divergence \
         from the pane's own stored dimensions ({stored_dimensions:?}) -- proving the three \
         sizes do NOT stay consistent for free, and that TerminalPane::resize's job (updating \
         all three together) is load-bearing, not redundant caution"
    );
}

/// Terminal resize handoff review gate, item 3: **real output across a
/// resize** -- a real child writes the same fixed-width text before and
/// after a resize, and it must wrap at the *new* column count, not the
/// old one. Against a real PTY child (`/bin/sh` plus `printf`), not a
/// synthesised byte stream -- the same standard the P1/P2 filter corpus
/// above already holds itself to.
#[test]
fn real_output_wraps_at_the_new_column_count_not_the_old_one() {
    let mut scratch = ScratchPane::launch();
    scratch.pane.write_input(b"printf 'READY_017E\\n'\n");
    assert!(scratch.poll_until("READY_017E"));

    // 30 non-whitespace characters. At the launch-time default (80
    // columns), this fits entirely inside one row.
    let marker_line = "Q".repeat(30);
    scratch
        .pane
        .write_input(format!("printf '{marker_line}\\n'\n").as_bytes());
    assert!(scratch.poll_until(&marker_line));
    assert_eq!(
        scratch.longest_run_in_any_row('Q'),
        30,
        "at the launch-time 80-column width, 30 characters must fit on one row unwrapped"
    );

    // Narrow the pane to fewer columns than the marker is wide.
    scratch.pane.resize(24, 20).expect("resize must succeed");

    scratch
        .pane
        .write_input(format!("printf '{marker_line}\\n'\n").as_bytes());
    // `test-process-leak.md`'s own documented Fix for this family: the
    // wait must poll the *exact* condition the assertion below checks,
    // not a weaker stand-in for it. The first draft broke on `<= 20`
    // (count >= 1 and longest run not yet past the new width), which a
    // transient, not-yet-fully-landed render of the second occurrence
    // can satisfy -- a shorter run (seen as 18 in one real recurrence)
    // reads as "already narrow enough" and lets the loop stop before
    // the grid has actually settled to the real new wrap.
    for _ in 0..200 {
        scratch.pane.poll();
        if scratch.rendered_text().matches(&marker_line).count() >= 1
            && scratch.longest_run_in_any_row('Q') == 20
        {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }

    assert_eq!(
        scratch.longest_run_in_any_row('Q'),
        20,
        "the same 30-character line must now wrap at the new 20-column width, not the old \
         80-column one -- proving the emulator is actually using the resized grid, not a \
         stale one"
    );
}

/// Terminal resize handoff review gate, item 5: **minimum size
/// honoured** -- a request below [`MIN_ROWS`]/[`MIN_COLS`] must clamp,
/// not produce a zero/negative grid (an ioctl that fails, or a `Term`
/// that panics) and not be refused outright (a too-small pane must
/// still show a small terminal).
#[test]
fn resize_below_the_minimum_clamps_rather_than_refusing_or_going_to_zero() {
    let mut scratch = ScratchPane::launch();

    scratch
        .pane
        .resize(0, 0)
        .expect("a below-minimum request must clamp, not error");

    assert_eq!(
        scratch.pane.dimensions(),
        (MIN_ROWS, MIN_COLS),
        "a zero/zero request must clamp to the documented floor, not to zero and not be refused"
    );
    assert_eq!(
        alacritty_terminal::grid::Dimensions::screen_lines(&scratch.pane.term),
        MIN_ROWS as usize,
        "Term's own grid must reflect the clamped floor, not the requested zero"
    );
}

/// Terminal resize handoff review gate, item 4: **a resize storm does
/// not produce a syscall storm.** Simulates a window-drag: many calls
/// computing the *same* clamped grid size (what many `WindowResized`
/// events collapse to before a real glyph/line boundary is crossed),
/// interleaved with the occasional call that actually changes the
/// target. Only the calls that change the target may reach the real PTY
/// ioctl/`Term::resize` -- proven by [`TerminalPane::real_resize_count`],
/// test-only instrumentation on the exact branch that does real work,
/// not an assumption about timing.
#[test]
fn many_resize_calls_collapsing_to_the_same_grid_touch_the_pty_only_once() {
    let mut scratch = ScratchPane::launch();
    assert_eq!(
        scratch.pane.real_resize_count(),
        0,
        "launch must not itself count as a resize -- it is the starting size, not a resize to it"
    );

    // A drag: 500 events all computing the identical clamped grid.
    for _ in 0..500 {
        scratch.pane.resize(30, 55).expect("resize must succeed");
    }
    assert_eq!(
        scratch.pane.real_resize_count(),
        1,
        "500 calls to the same target size must touch the PTY/Term exactly once, not 500 times"
    );

    // A real glyph/line boundary is crossed once, then the drag
    // continues at the new size.
    for _ in 0..500 {
        scratch.pane.resize(31, 55).expect("resize must succeed");
    }
    assert_eq!(
        scratch.pane.real_resize_count(),
        2,
        "a genuine size change must still go through exactly once, and only once, no matter how \
         many further calls repeat it"
    );
}

/// RFC-017 Amendment 1, PR-A1-B: P1 re-enumerated against the new shape.
/// The two tests above prove real PTY bytes reach the grid through the
/// filter; this proves, by scanning the crate's own source, that there
/// is nowhere else in production code they could have come from. A new
/// production call site fails this test **by name** -- the second half
/// of P1's own requirement ("do not amend the existing enumeration to
/// accommodate the new path without first checking whether it belongs
/// there").
///
/// **Counts occurrences of `.advance(`, not files containing it**
/// (response 203, Required): a file-level check would pass a *second*
/// `.advance(` added inside `surface/terminal.rs` itself -- not a
/// hypothetical, the single most likely regression, since a resize
/// handler or a fast path for large writes would naturally be added to
/// the file that already owns the emulator. Counting occurrences turns
/// that from a silent pass into the same by-name failure a call site in
/// a different file already produces.
///
/// **What this does not cover, stated rather than implied**: this scans
/// for the one seam production code uses to reach `Processor::advance`,
/// not for every way `alacritty_terminal` could mutate `self.term`. A
/// call that reached `self.term`'s grid through a different
/// `alacritty_terminal` entry point (not `Processor::advance`) is a
/// second ingress this scan cannot see. Not covered elsewhere in this
/// crate today; `Term::grid_mut()` is not called anywhere in this module
/// (see the module doc's P2 note), which is the closest existing check,
/// but it is a narrower claim than "nothing else mutates `self.term`."
///
/// Ablated manually twice (not left as permanent tests, per this
/// project's convention for P1/P2-style ablations): a second,
/// filter-bypassing `.advance(` call in a throwaway *file* elsewhere in
/// the crate (caught even by the original, weaker file-level version of
/// this test); and, per response 203, a second `.advance(` added
/// *inside* `surface/terminal.rs` itself -- the case the file-level
/// version would have missed. Both confirmed this test failed (the
/// second by total count, not by a new file name), both removed.
#[test]
fn only_one_call_site_ever_advances_a_terminal_processor_in_the_crate() {
    let occurrences = count_occurrences_in_crate(".advance(");
    let total: usize = occurrences.iter().map(|(_, count)| count).sum();

    assert_eq!(
        (total, occurrences.as_slice()),
        (1, [("surface/terminal.rs".to_string(), 1)].as_slice()),
        "exactly one Processor::advance call may exist in production code -- P1's single \
         ingress. A second occurrence, even inside surface/terminal.rs itself, is a second, \
         potentially unfiltered write path into the emulator, not a place to add an allowlist \
         entry."
    );
}

/// RFC-017 Amendment 1, PR-A1-B: P2 re-enumerated against the new shape.
/// `TerminalReader::drain_available` is the one place PTY bytes leave
/// the channel; `TerminalReader` is not `Clone` (see its own module
/// doc), so the type already makes a second *owner* unrepresentable --
/// this enumeration is the remaining check the type cannot make on its
/// own: that no second *call site* exists that could, in principle,
/// call `drain_available` through a borrow of the one owner this crate
/// does have (`TerminalPane.reader`).
///
/// **Counts occurrences, not files** (response 203, Required), for the
/// same reason as the `Processor::advance` scan above: a file-level
/// check would pass a second `drain_available()` call added inside
/// `surface/terminal.rs` itself.
///
/// Ablated manually twice: a second `drain_available()` call in a
/// throwaway file elsewhere in the crate, and a second call added
/// *inside* `surface/terminal.rs` itself -- both confirmed this test
/// failed, both removed.
#[test]
fn only_this_field_drains_a_terminalreader_in_the_crate() {
    let occurrences = count_occurrences_in_crate(".drain_available(");
    let total: usize = occurrences.iter().map(|(_, count)| count).sum();

    assert_eq!(
        (total, occurrences.as_slice()),
        (1, [("surface/terminal.rs".to_string(), 1)].as_slice()),
        "exactly one TerminalReader::drain_available call may exist in production code -- \
         P2's 'exactly one consumer', now checked by total occurrence count rather than by \
         which files contain at least one, since the latter would pass a second call added \
         inside surface/terminal.rs itself."
    );
}

/// RFC-017 Amendment 1, PR-A1-C: P2 extended to the wake `eventfd`,
/// per response 205's fourth constraint -- unlike the shutdown
/// `eventfd`, which stays entirely inside `tekstide-core`, the wake
/// signal genuinely needs a real caller in this crate, so it needs its
/// own enumeration rather than inheriting the shutdown fd's
/// "unreachable from this crate" claim. `TerminalPane::wake_notifier`
/// is the one way this crate can ever obtain a `WakeNotifier`; this
/// proves only one production call site ever asks for one.
///
/// Ablated manually: a second `wake_notifier()` call added inside
/// `shell.rs` itself, confirmed this test failed on total count, removed.
#[test]
fn only_one_call_site_ever_asks_a_terminalpane_for_its_wake_notifier() {
    let occurrences = count_occurrences_in_crate(".wake_notifier(");
    let total: usize = occurrences.iter().map(|(_, count)| count).sum();

    assert_eq!(
        (total, occurrences.as_slice()),
        (1, [("shell.rs".to_string(), 1)].as_slice()),
        "exactly one production call may ever ask a TerminalPane for its wake notifier -- a \
         second occurrence is a second potential subscriber to reader-thread readiness, not a \
         place to add an allowlist entry."
    );
}

/// RFC-017 Amendment 1, PR-A1-C: the companion enumeration to
/// [`only_one_call_site_ever_asks_a_terminalpane_for_its_wake_notifier`]
/// -- obtaining a `WakeNotifier` is only half of P2's extended claim;
/// this proves only one production call site ever blocks on one, so a
/// second, independent consumer of a pane's wake signal cannot be added
/// silently even by a caller that already held a valid `WakeNotifier`
/// from elsewhere.
///
/// Ablated manually: a second `block_until_woken()` call added inside
/// `shell.rs` itself, confirmed this test failed on total count, removed.
#[test]
fn only_one_call_site_ever_blocks_on_a_wake_notifier() {
    let occurrences = count_occurrences_in_crate(".block_until_woken(");
    let total: usize = occurrences.iter().map(|(_, count)| count).sum();

    assert_eq!(
        (total, occurrences.as_slice()),
        (1, [("shell.rs".to_string(), 1)].as_slice()),
        "exactly one production call may ever block on a WakeNotifier -- a second occurrence \
         is a second consumer of the same reader's wake signal."
    );
}

/// Total occurrences of `needle` across this crate's production `.rs`
/// files (test files excluded), grouped by file and sorted by path --
/// the shape both P1 and P2's enumerations need, factored out once
/// rather than duplicated per property.
fn count_occurrences_in_crate(needle: &str) -> Vec<(String, usize)> {
    let mut files = Vec::new();
    collect_rs_files(&crate_src_dir(), &mut files);

    let mut occurrences: Vec<(String, usize)> = files
        .iter()
        .filter(|path| path.file_name().and_then(|name| name.to_str()) != Some("tests.rs"))
        .filter_map(|path| {
            let content = std::fs::read_to_string(path).expect("readable source file");
            let count = content.matches(needle).count();
            (count > 0).then(|| (relative_to_src(path), count))
        })
        .collect();
    occurrences.sort();
    occurrences
}

fn crate_src_dir() -> PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src")
}

fn collect_rs_files(dir: &std::path::Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).expect("crate src dir must exist") {
        let path = entry.expect("readable dir entry").path();
        if path.is_dir() {
            collect_rs_files(&path, out);
        } else if path.extension().and_then(|ext| ext.to_str()) == Some("rs") {
            out.push(path);
        }
    }
}

fn relative_to_src(path: &std::path::Path) -> String {
    path.strip_prefix(crate_src_dir())
        .expect("scanned path should be under the crate src dir")
        .to_string_lossy()
        .replace(std::path::MAIN_SEPARATOR, "/")
}

// --- RFC-054 PR-054-C: the scrollback cap is measured, not chosen --------------

/// Ordinary coloured output, one full-width line at a time: eight-cell runs, the
/// colour changing between them, so the grid holds real attributes and not a
/// page of blanks.
fn ordinary_output(columns: usize, lines: usize) -> Vec<u8> {
    let mut out = Vec::new();
    for line in 0..lines {
        out.extend_from_slice(b"\x1b[0m");
        let (mut written, mut color) = (0, 31);
        while written < columns {
            out.extend_from_slice(format!("\x1b[{color}m").as_bytes());
            let run = 8.min(columns - written);
            out.extend(std::iter::repeat_n(b'a' + (line % 26) as u8, run));
            written += run;
            color = 31 + (color - 30) % 7;
        }
        out.extend_from_slice(b"\r\n");
    }
    out
}

/// What `Term` holds after `lines` lines of ordinary output at `columns` columns
/// with `history` lines of scrollback allowed -- **the allocator's own count**
/// (`alloc_probe`), not a struct size multiplied out. The output buffer is
/// dropped before the second reading, so only the emulator is counted.
fn measured_bytes(columns: usize, history: usize, lines: usize) -> (usize, usize) {
    let before = crate::alloc_probe::live_bytes();
    let mut term = Term::new(
        super::pane_config_with(history),
        &PaneSize {
            rows: ROWS,
            cols: columns,
        },
        VoidListener,
    );
    feed(&mut term, &ordinary_output(columns, lines));
    let held = (crate::alloc_probe::live_bytes() - before) as usize;
    (term.grid().total_lines(), held)
}

/// The cost model `MAX_SCROLLBACK_LINES` was chosen from is **never below what
/// the allocator reports**, re-measured every run: across widths, across history
/// sizes from a handful of lines to the cap, and at the specific sizes where the
/// block count was seen to run ahead of `ceil(lines / 1024)` (11,016 and 10,004
/// lines, and the exact block edges). If a dependency update makes a cell
/// heavier or changes the block, this fails before the cap silently stops
/// meaning 64 MB. Ablated by lowering `SCROLLBACK_BYTES_PER_CELL`, or
/// `SCROLLBACK_BLOCK_SLACK` to 1.
#[test]
fn the_measured_cost_of_a_pane_never_exceeds_the_model() {
    let mut histories: Vec<usize> = (10..=12_000).step_by(499).collect();
    histories.extend([
        1_000, 1_001, 1_023, 1_024, 2_024, 3_000, 4_072, 6_119, 6_120, 10_004, 11_016, 11_017,
        12_000,
    ]);
    let mut closest = 0.0f64;
    for columns in [80usize, 200, 400] {
        for &history in &histories {
            let (lines, held) = measured_bytes(columns, history, history + ROWS + 10);
            assert_eq!(lines, ROWS + history, "the history must actually fill");
            let model = tekstide_core::config::scrollback_bytes(history, columns, ROWS);
            assert!(
                held <= model,
                "{columns} columns x {history} lines: measured {held} bytes, model says {model}"
            );
            closest = closest.max(held as f64 / model as f64);
        }
    }
    eprintln!(
        "closest the measurement came to the model: {:.1}%",
        closest * 100.0
    );
}

/// **D7, held to its own words:** one pane *at the cap* stays under 64 MB -- at
/// 80 columns, at 200 (the width the cap was measured for), and at 400, where the
/// width guard keeps fewer lines. Filled with real output through the real
/// emulator and counted by the allocator. Ablated by raising
/// `MAX_SCROLLBACK_LINES` or by removing the width guard.
#[test]
fn a_pane_at_the_cap_stays_under_the_memory_budget() {
    use tekstide_core::config::{
        MAX_SCROLLBACK_LINES, SCROLLBACK_BUDGET_BYTES, effective_scrollback_lines,
    };
    for columns in [80usize, 200, 400] {
        let history = effective_scrollback_lines(MAX_SCROLLBACK_LINES, columns, ROWS);
        let (lines, held) = measured_bytes(columns, history, history + ROWS + 10);
        assert_eq!(lines, ROWS + history);
        eprintln!(
            "{columns} columns at {history} lines of history: {:.1} MB",
            held as f64 / 1_048_576.0
        );
        assert!(
            held <= SCROLLBACK_BUDGET_BYTES,
            "{columns} columns x {history} lines holds {held} bytes, over the \
             {SCROLLBACK_BUDGET_BYTES} budget"
        );
    }
    // ...and the cap is the *maximum*: at the measured width it is really
    // reached, so the test above is not passing on an under-filled pane.
    assert_eq!(
        effective_scrollback_lines(MAX_SCROLLBACK_LINES, 200, ROWS),
        MAX_SCROLLBACK_LINES
    );
}

/// The width guard on a live pane: making it wider than the budget allows at the
/// requested history reduces what the grid keeps; making it narrower again gives
/// the room back. Ablated by removing the call in `resize`.
#[test]
fn a_wider_pane_keeps_fewer_lines_and_a_narrower_one_gets_them_back() {
    let mut scratch = ScratchPane::launch();
    let cap = tekstide_core::config::MAX_SCROLLBACK_LINES;
    scratch.pane.set_scrollback_lines(cap);
    assert_eq!(scratch.pane.scrollback_in_force(), cap);
    scratch.pane.resize(30, 400).expect("resize");
    let wide = scratch.pane.scrollback_in_force();
    assert!(wide < cap, "{wide}");
    assert_eq!(
        wide,
        tekstide_core::config::effective_scrollback_lines(cap, 400, 30)
    );
    scratch.pane.resize(30, 120).expect("resize");
    assert_eq!(scratch.pane.scrollback_in_force(), cap);
}

/// Setting the scrollback of a pane that **already holds history** trims it from
/// the oldest end and keeps the rest; raising it again does not invent lines.
#[test]
fn changing_the_scrollback_of_a_pane_that_holds_output_trims_the_oldest() {
    let mut term = Term::new(
        super::pane_config_with(1_000),
        &PaneSize {
            rows: ROWS,
            cols: COLS,
        },
        VoidListener,
    );
    let mut numbered = Vec::new();
    for line in 0..1_500 {
        numbered.extend_from_slice(format!("line {line:05}\r\n").as_bytes());
    }
    feed(&mut term, &numbered);
    assert_eq!(term.grid().total_lines(), ROWS + 1_000);
    term.set_options(super::pane_config_with(100));
    assert_eq!(term.grid().total_lines(), ROWS + 100);
    term.set_options(super::pane_config_with(1_000));
    assert_eq!(
        term.grid().total_lines(),
        ROWS + 100,
        "raising the limit keeps what is there and invents nothing"
    );
}

// ---------------------------------------------------------------------------------------------
// RFC-083 F9: the terminal's cursor. Each property at the cheapest level that can show it: the cell
// the block covers is a pure function of a bare `Term`; how a run is drawn is a pure function of a
// run; which pane is filled is the shell's one `active_terminal_focus` predicate (the capture
// shows it). Nothing here starts a pane.
// ---------------------------------------------------------------------------------------------

use super::grid_colors::{CursorCells, Run, cursor_cells, styled_rows, styled_runs};

fn cursor_term(rows: usize, cols: usize) -> Term<VoidListener> {
    Term::new(pane_config(), &PaneSize { rows, cols }, VoidListener)
}

#[test]
fn the_cursor_covers_the_cell_where_the_next_character_goes() {
    let mut term = cursor_term(24, 80);
    assert_eq!(
        cursor_cells(&term, 24, 80),
        Some(CursorCells {
            row: 0,
            first_column: 0,
            width: 1
        }),
        "a fresh terminal's cursor is in the first cell"
    );
    feed(&mut term, b"abc\r\nde");
    assert_eq!(
        cursor_cells(&term, 24, 80),
        Some(CursorCells {
            row: 1,
            first_column: 2,
            width: 1
        })
    );
}

#[test]
fn a_cursor_on_a_double_width_character_covers_both_of_its_cells() {
    let mut term = cursor_term(24, 80);
    feed(&mut term, "x漢y".as_bytes());
    // After "x漢y" the next character goes in column 4. Go back to the wide character's first cell,
    // then to its second (the spacer): the emulator reports both as the first.
    feed(&mut term, b"\x1b[2G");
    assert_eq!(
        cursor_cells(&term, 24, 80),
        Some(CursorCells {
            row: 0,
            first_column: 1,
            width: 2
        }),
        "on the character's first cell"
    );
    feed(&mut term, b"\x1b[3G");
    assert_eq!(
        cursor_cells(&term, 24, 80),
        Some(CursorCells {
            row: 0,
            first_column: 1,
            width: 2
        }),
        "on its spacer cell the block still covers both"
    );
    feed(&mut term, b"\x1b[4G");
    assert_eq!(
        cursor_cells(&term, 24, 80),
        Some(CursorCells {
            row: 0,
            first_column: 3,
            width: 1
        }),
        "on the next character it is one cell again"
    );
}

#[test]
fn the_cursor_follows_the_visible_row_when_the_view_is_scrolled_and_vanishes_when_it_scrolls_out() {
    use alacritty_terminal::grid::Scroll;
    let mut term = cursor_term(10, 40);
    // Forty lines of history, then the cursor to row 4 (line 3).
    for line in 0..40 {
        feed(&mut term, format!("line {line}\r\n").as_bytes());
    }
    feed(&mut term, b"\x1b[4;1H");
    assert_eq!(cursor_cells(&term, 10, 40).map(|c| c.row), Some(3));

    term.scroll_display(Scroll::Delta(2));
    assert_eq!(
        cursor_cells(&term, 10, 40).map(|c| c.row),
        Some(5),
        "scrolled back two lines, the cursor's line is two rows lower in view"
    );

    term.scroll_display(Scroll::Delta(6));
    assert_eq!(
        cursor_cells(&term, 10, 40),
        None,
        "scrolled until its line is below the view, it is not drawn"
    );

    term.scroll_display(Scroll::Bottom);
    assert_eq!(cursor_cells(&term, 10, 40).map(|c| c.row), Some(3));
}

#[test]
fn a_cursor_outside_the_pane_after_a_resize_is_not_drawn() {
    let mut term = cursor_term(24, 80);
    feed(&mut term, b"\x1b[12;60H");
    assert_eq!(
        cursor_cells(&term, 24, 80),
        Some(CursorCells {
            row: 11,
            first_column: 59,
            width: 1
        })
    );
    assert_eq!(
        cursor_cells(&term, 10, 80),
        None,
        "the pane now has fewer rows than the cursor's row"
    );
    assert_eq!(
        cursor_cells(&term, 24, 40),
        None,
        "the pane now has fewer columns than the cursor's column"
    );
}

#[test]
fn a_program_cannot_hide_the_cursor_or_change_its_shape() {
    // The filter blocks `set_mode` and `set_cursor_style` (RFC-009), so these reach the emulator as
    // nothing; the cursor is still where it was and is still drawn. Through the real filter, not
    // around it.
    let mut term = cursor_term(24, 80);
    let mut processor = Processor::<StdSyncHandler>::new();
    let mut filtered = super::filter::SecurityFilter::new(&mut term);
    // Hide cursor (DECTCEM), a block-to-bar shape change (DECSCUSR), and a blink on.
    processor.advance(&mut filtered, b"ab\x1b[?25l\x1b[6 q\x1b[?12h");
    assert_eq!(
        cursor_cells(&term, 24, 80),
        Some(CursorCells {
            row: 0,
            first_column: 2,
            width: 1
        })
    );
}

fn palette() -> TerminalPalette {
    TerminalPalette::default()
}

fn rgb3(colour: Colour) -> [f32; 3] {
    [colour.r, colour.g, colour.b]
}

/// A run, as the grid builds one: text, foreground, background, and whether it is the cursor's.
fn run(text: &str, fg: [f32; 3], bg: [f32; 3], cursor: bool) -> Run {
    Run {
        text: text.to_string(),
        fg,
        bg,
        cursor,
    }
}

fn fg() -> [f32; 3] {
    rgb3(palette().foreground)
}

fn bg() -> [f32; 3] {
    rgb3(palette().background)
}

#[test]
fn the_cursors_cells_are_their_own_run_and_the_rest_of_the_row_is_unchanged() {
    let mut term = cursor_term(3, 8);
    feed(&mut term, b"abc");
    // Cursor at column 3, the blank after "abc".
    let runs = styled_runs(&term, 3, 8, &palette());
    assert_eq!(
        runs[0],
        vec![
            run("abc", fg(), bg(), false),
            run(" ", fg(), bg(), true),
            run("    ", fg(), bg(), false),
        ],
        "the cell under the cursor is split out; the cells around it keep their run"
    );
    // On a character in the middle of a run: the run is split around it.
    feed(&mut term, b"\x1b[2G");
    let runs = styled_runs(&term, 3, 8, &palette());
    assert_eq!(
        runs[0],
        vec![
            run("a", fg(), bg(), false),
            run("b", fg(), bg(), true),
            run("c     ", fg(), bg(), false),
        ]
    );
    // Rows without the cursor are exactly what `styled_rows` gives.
    assert_eq!(
        runs[1]
            .iter()
            .map(|r| (r.text.clone(), r.fg))
            .collect::<Vec<_>>(),
        styled_rows(&term, 3)[1]
    );
}

#[test]
fn the_cursor_changes_no_character_the_terminal_draws() {
    let mut term = cursor_term(5, 20);
    feed(
        &mut term,
        "plain \x1b[31mred\x1b[0m 漢字 end\r\nsecond line".as_bytes(),
    );
    for column_count in [20usize, 3] {
        let with: Vec<String> = styled_runs(&term, 5, column_count, &palette())
            .into_iter()
            .map(|runs| runs.into_iter().map(|r| r.text).collect())
            .collect();
        let without: Vec<String> = styled_rows(&term, 5)
            .into_iter()
            .map(|runs| runs.into_iter().map(|(t, _)| t).collect())
            .collect();
        assert_eq!(with, without, "text is the same with the cursor split out");
    }
}

#[test]
fn a_double_width_cursor_is_one_run_of_both_cells() {
    let mut term = cursor_term(2, 10);
    feed(&mut term, "漢x\r".as_bytes());
    let runs = styled_runs(&term, 2, 10, &palette());
    let cursor_runs: Vec<&Run> = runs[0].iter().filter(|r| r.cursor).collect();
    assert_eq!(cursor_runs.len(), 1);
    assert_eq!(
        cursor_runs[0].text, "漢 ",
        "the character and its spacer cell"
    );
}

// ---------------------------------------------------------------------------------------------
// RFC-083 T0 (review 758): the terminal draws in its own palette. Each property at the cheapest level:
// the resolution of a cell's color is a pure function of a color and a palette; what a cell comes to
// (reverse video, hidden text, a background) is a pure function of a bare `Term`; how a run is drawn
// is a pure function of a run. The capture shows the pixels.
// ---------------------------------------------------------------------------------------------

use alacritty_terminal::vte::ansi::{Color as CellColor, NamedColor};
use tekstide_core::config::{Colour, TerminalPalette};

use super::grid_colors::resolve_color;

#[test]
fn a_cells_named_and_indexed_sixteen_resolve_to_the_palettes_named_colors() {
    let p = palette();
    let named = [
        NamedColor::Black,
        NamedColor::Red,
        NamedColor::Green,
        NamedColor::Yellow,
        NamedColor::Blue,
        NamedColor::Magenta,
        NamedColor::Cyan,
        NamedColor::White,
        NamedColor::BrightBlack,
        NamedColor::BrightRed,
        NamedColor::BrightGreen,
        NamedColor::BrightYellow,
        NamedColor::BrightBlue,
        NamedColor::BrightMagenta,
        NamedColor::BrightCyan,
        NamedColor::BrightWhite,
    ];
    for (index, name) in named.into_iter().enumerate() {
        let expected = rgb3(p.named[index]);
        assert_eq!(
            resolve_color(CellColor::Named(name), &p),
            expected,
            "{name:?}"
        );
        assert_eq!(
            resolve_color(CellColor::Indexed(index as u8), &p),
            expected,
            "indexed {index}"
        );
    }
}

#[test]
fn the_default_colors_resolve_to_the_terminals_foreground_and_background() {
    let p = palette();
    for name in [
        NamedColor::Foreground,
        NamedColor::BrightForeground,
        NamedColor::DimForeground,
        NamedColor::Cursor,
    ] {
        assert_eq!(
            resolve_color(CellColor::Named(name), &p),
            fg(),
            "{name:?} is the default foreground"
        );
    }
    assert_eq!(
        resolve_color(CellColor::Named(NamedColor::Background), &p),
        bg()
    );
}

#[test]
fn a_dim_named_color_resolves_to_its_ordinary_color() {
    let p = palette();
    let pairs = [
        (NamedColor::DimBlack, 0),
        (NamedColor::DimRed, 1),
        (NamedColor::DimGreen, 2),
        (NamedColor::DimYellow, 3),
        (NamedColor::DimBlue, 4),
        (NamedColor::DimMagenta, 5),
        (NamedColor::DimCyan, 6),
        (NamedColor::DimWhite, 7),
    ];
    for (dim, ordinary) in pairs {
        assert_eq!(
            resolve_color(CellColor::Named(dim), &p),
            rgb3(p.named[ordinary]),
            "{dim:?}: dim is type (F10), so it draws as its ordinary color, not a darker second one"
        );
    }
}

#[test]
fn indexed_sixteen_to_two_fifty_five_are_xterms_cube_and_gray_ramp() {
    let p = palette();
    let at = |index: u8| resolve_color(CellColor::Indexed(index), &p);
    let level = |value: u8| f32::from(value) / 255.0;
    // The two ends of the cube and the ramp, as literal values.
    assert_eq!(at(16), [0.0, 0.0, 0.0], "the cube's first");
    assert_eq!(
        at(21),
        [0.0, 0.0, 1.0],
        "pure blue, the last of its first row"
    );
    assert_eq!(at(231), [1.0, 1.0, 1.0], "the cube's last");
    assert_eq!(at(232), [level(8); 3], "the ramp's first");
    assert_eq!(at(255), [level(238); 3], "the ramp's last");
    // And two the program names often: the orange of 208, the middle gray of 245.
    assert_eq!(at(208), [1.0, level(135), 0.0]);
    assert_eq!(at(245), [level(138); 3]);
    // Every index, against xterm's own formula (levels 0, then 55 + 40 n), written independently.
    for index in 16u8..=231 {
        let n = u32::from(index) - 16;
        let channel = |v: u32| if v == 0 { 0 } else { 55 + 40 * v };
        let expected = [
            channel(n / 36) as f32 / 255.0,
            channel(n / 6 % 6) as f32 / 255.0,
            channel(n % 6) as f32 / 255.0,
        ];
        assert_eq!(at(index), expected, "cube index {index}");
    }
    for index in 232u8..=255 {
        let gray = (8 + 10 * (u32::from(index) - 232)) as f32 / 255.0;
        assert_eq!(at(index), [gray; 3], "ramp index {index}");
    }
}

#[test]
fn a_color_given_as_rgb_is_drawn_as_asked() {
    use alacritty_terminal::vte::ansi::Rgb;
    let p = palette();
    assert_eq!(
        resolve_color(
            CellColor::Spec(Rgb {
                r: 255,
                g: 0,
                b: 128
            }),
            &p
        ),
        [1.0, 0.0, 128.0 / 255.0]
    );
}

#[test]
fn a_row_of_real_output_carries_the_resolved_colors_end_to_end() {
    // Through the real emulator: a named color, an indexed one above 15, a true color.
    let mut term = cursor_term(2, 30);
    feed(
        &mut term,
        b"\x1b[31mR\x1b[38;5;208mO\x1b[38;2;1;2;3mT\x1b[0m",
    );
    let runs = &styled_runs(&term, 2, 30, &palette())[0];
    assert_eq!(runs[0], run("R", rgb3(palette().named[1]), bg(), false));
    assert_eq!(
        runs[1],
        run("O", [1.0, 135.0 / 255.0, 0.0], bg(), false),
        "208 is the cube's orange, not the default text color it used to fall back to"
    );
    assert_eq!(
        runs[2],
        run("T", [1.0 / 255.0, 2.0 / 255.0, 3.0 / 255.0], bg(), false)
    );
}

#[test]
fn a_default_background_draws_no_highlight_and_a_named_one_does() {
    use iced::Background;
    let mut term = cursor_term(2, 30);
    feed(&mut term, b"plain \x1b[43mwarn\x1b[0m");
    let runs = &styled_runs(&term, 2, 30, &palette())[0];
    assert_eq!(runs[0].text, "plain ");
    let plain = super::grid_colors::run_span(runs[0].clone(), true, &palette());
    assert!(
        plain.highlight.is_none(),
        "the terminal's own background is painted once, behind"
    );
    assert_eq!(runs[1].text, "warn");
    assert_eq!(runs[1].bg, rgb3(palette().named[3]));
    let warn = super::grid_colors::run_span(runs[1].clone(), true, &palette());
    let highlight = warn
        .highlight
        .expect("a cell on another background draws it");
    assert_eq!(
        highlight.background,
        Background::Color(iced::Color::from_rgb(0.80, 0.80, 0.0)),
        "Yellow, behind the cell"
    );
}

#[test]
fn a_background_a_program_names_as_the_terminals_own_draws_none() {
    // `#141417` is `[0.08, 0.08, 0.09]` to the byte the palette holds, within rounding: a program that
    // names the terminal's own background as an exact value gets the same as the default, none.
    let mut term = cursor_term(1, 10);
    feed(&mut term, b"\x1b[49mx\x1b[0m");
    let runs = &styled_runs(&term, 1, 10, &palette())[0];
    assert_eq!(runs[0].bg, bg(), "`49` is the default background");
    let span = super::grid_colors::run_span(runs[0].clone(), true, &palette());
    assert!(span.highlight.is_none());
}

#[test]
fn reverse_video_swaps_the_two_resolved_colors() {
    let mut term = cursor_term(3, 20);
    // Default colors: the terminal's background on its default foreground.
    feed(&mut term, b"\x1b[7mrev\x1b[0m\r\n");
    // Named colors: red on blue, reversed, is blue on red.
    feed(&mut term, b"\x1b[31;44m\x1b[7mnamed\x1b[0m\r\n");
    let rows = styled_runs(&term, 3, 20, &palette());
    assert_eq!(rows[0][0], run("rev", bg(), fg(), false));
    assert_eq!(
        rows[1][0],
        run(
            "named",
            rgb3(palette().named[4]),
            rgb3(palette().named[1]),
            false
        )
    );
    // And it is drawn: the reversed default is a highlight of the default foreground.
    let span = super::grid_colors::run_span(rows[0][0].clone(), true, &palette());
    assert!(span.highlight.is_some());
}

#[test]
fn hidden_text_draws_spaces_and_keeps_its_background() {
    let mut term = cursor_term(3, 20);
    feed(&mut term, b"[\x1b[8mhidden\x1b[0m]\r\n");
    feed(&mut term, b"\x1b[44;8mxy\x1b[0m\r\n");
    // A double-width character: its two cells stay two cells, as spaces.
    feed(&mut term, "\x1b[8m漢\x1b[0m|".as_bytes());
    let rows = styled_runs(&term, 3, 20, &palette());
    let text = |row: usize| rows[row].iter().map(|r| r.text.clone()).collect::<String>();
    assert_eq!(&text(0)[..8], "[      ]", "six spaces where `hidden` was");
    assert!(!text(0).contains("hidden"));
    let blue = rows[1]
        .iter()
        .find(|r| r.bg == rgb3(palette().named[4]))
        .expect("the hidden cells keep their background");
    assert_eq!(blue.text, "  ");
    assert_eq!(
        &text(2)[..3],
        "  |",
        "a double-width hidden character is two spaces"
    );
    for row in &rows {
        assert_eq!(
            row.iter().map(|r| r.text.chars().count()).sum::<usize>(),
            20,
            "no row gained or lost a cell"
        );
    }
}

#[test]
fn the_keyboard_terminals_cursor_is_a_filled_block_and_any_other_is_a_hollow_box() {
    use iced::{Background, Color};
    let p = palette();
    let default_fg = Color::from_rgb(0.85, 0.85, 0.85);
    let terminal_bg = Color::from_rgb(0.08, 0.08, 0.09);
    let red = rgb3(p.named[1]);
    let cursor = run("r", red, bg(), true);

    let filled = super::grid_colors::run_span(cursor.clone(), true, &p);
    let highlight = filled.highlight.expect("a filled block has a background");
    assert_eq!(highlight.background, Background::Color(default_fg));
    assert_eq!(
        filled.color,
        Some(terminal_bg),
        "its character is in the terminal's background color"
    );

    let hollow = super::grid_colors::run_span(cursor, false, &p);
    let highlight = hollow.highlight.expect("a hollow box has a border");
    assert_eq!(
        highlight.background,
        Background::Color(Color::TRANSPARENT),
        "nothing is filled over a default background"
    );
    assert_eq!(highlight.border.width, 1.0, "one pixel wide");
    assert_eq!(highlight.border.color, default_fg);
    assert_eq!(
        hollow.color,
        Some(Color::from_rgb(red[0], red[1], red[2])),
        "the character keeps its own color"
    );

    let text = super::grid_colors::run_span(run("t", red, bg(), false), true, &p);
    assert!(text.highlight.is_none(), "ordinary text has neither");
}

#[test]
fn the_cursor_on_a_cell_with_a_background_of_its_own_takes_the_terminals_colors() {
    use iced::{Background, Color};
    let p = palette();
    let default_fg = Color::from_rgb(0.85, 0.85, 0.85);
    let terminal_bg = Color::from_rgb(0.08, 0.08, 0.09);
    let yellow = p.named[3];
    let mut term = cursor_term(1, 10);
    feed(&mut term, b"\x1b[30;43mA\x1b[0m\x1b[1G");
    let cell = styled_runs(&term, 1, 10, &p)[0]
        .iter()
        .find(|r| r.cursor)
        .expect("the cursor is on the A")
        .clone();
    assert_eq!(cell.bg, rgb3(yellow));

    // Filled: the block is the default foreground, whatever the cell's own background; the character
    // is the terminal's background.
    let filled = super::grid_colors::run_span(cell.clone(), true, &p);
    assert_eq!(
        filled.highlight.expect("block").background,
        Background::Color(default_fg)
    );
    assert_eq!(filled.color, Some(terminal_bg));

    // Hollow: one pixel of the default foreground, over the cell's own background.
    let hollow = super::grid_colors::run_span(cell, false, &p);
    let highlight = hollow.highlight.expect("box");
    assert_eq!(
        highlight.background,
        Background::Color(Color::from_rgb(yellow.r, yellow.g, yellow.b)),
        "the cell's own background stays under the box"
    );
    assert_eq!(highlight.border.width, 1.0);
    assert_eq!(highlight.border.color, default_fg);
}

#[test]
fn the_cursors_block_pair_is_the_terminals_own_pair_and_clears_4_5() {
    use tekstide_core::config::contrast_ratio;
    let p = palette();
    // The block is the default foreground and its character the terminal's background: the same pair
    // the default text is read in, swapped, which D8 holds in `tekstide-core`.
    let ratio = contrast_ratio(p.background, p.foreground);
    assert!(ratio >= 4.5, "the character under the block: {ratio:.2}:1");
}

#[test]
fn the_grid_is_painted_on_the_terminals_own_background() {
    use iced::{Background, Color};
    let style = super::grid_colors::terminal_ground(&palette());
    assert_eq!(
        style.background,
        Some(Background::Color(Color::from_rgb(0.08, 0.08, 0.09)))
    );
}

/// RFC-083 T0 (review 758): what building one pane's rows costs, on a full 24x80 screen of text that
/// changes color every few cells (the worst case for run splitting, which T0's cell backgrounds and
/// reverse video add to). **Not a correctness property**: a wall-clock number, so `#[ignore]`d like the
/// register's other wall-clock tests; run with `-- --ignored --nocapture` when the number is wanted.
#[test]
#[ignore = "wall-clock measurement, not a correctness property; run with `-- --ignored --nocapture`"]
fn building_a_full_pane_of_runs_cost_measurement() {
    let mut term = cursor_term(24, 80);
    for row in 0..24 {
        let mut line = String::new();
        for chunk in 0..16 {
            // Eight colors in turn, five cells each.
            line.push_str(&format!("\x1b[{}mabcde", 31 + (chunk + row) % 7));
        }
        line.push_str("\x1b[0m\r\n");
        feed(&mut term, line.as_bytes());
    }
    let mut samples: Vec<u128> = Vec::new();
    let mut spans = 0usize;
    for _ in 0..400 {
        let started = std::time::Instant::now();
        let rows = super::grid_colors::cost_measurement_call(&term, 24, 80);
        samples.push(started.elapsed().as_micros());
        spans = rows;
    }
    samples.sort_unstable();
    println!(
        "pane_run_build_cost rows=24 cols=80 spans={spans} samples={} p50_us={} p99_us={} max_us={}",
        samples.len(),
        samples[samples.len() / 2],
        samples[samples.len() * 99 / 100],
        samples[samples.len() - 1]
    );
}

/// RFC-083 T0 (review 758): the same measurement with a background that changes every five cells too,
/// so every cell boundary starts a new span. The worst case T0 adds. **After only**: before T0 a
/// background could not split a run. A wall-clock number, `#[ignore]`d like its sibling.
#[test]
#[ignore = "wall-clock measurement, not a correctness property; run with `-- --ignored --nocapture`"]
fn building_a_full_pane_of_runs_with_backgrounds_cost_measurement() {
    let mut term = cursor_term(24, 80);
    for row in 0..24usize {
        let mut line = String::new();
        for cell in 0..80usize {
            // The foreground changes every five cells and the background every three, so the two
            // sets of boundaries differ and the backgrounds add splits of their own.
            line.push_str(&format!(
                "\x1b[{};{}ma",
                31 + (cell / 5 + row) % 7,
                41 + (cell / 3 + row) % 7
            ));
        }
        line.push_str("\x1b[0m\r\n");
        feed(&mut term, line.as_bytes());
    }
    let mut samples: Vec<u128> = Vec::new();
    let mut spans = 0usize;
    for _ in 0..400 {
        let started = std::time::Instant::now();
        spans = super::grid_colors::cost_measurement_call(&term, 24, 80);
        samples.push(started.elapsed().as_micros());
    }
    samples.sort_unstable();
    println!(
        "pane_run_build_cost_with_backgrounds rows=24 cols=80 spans={spans} samples={} p50_us={} p99_us={} max_us={}",
        samples.len(),
        samples[samples.len() / 2],
        samples[samples.len() * 99 / 100],
        samples[samples.len() - 1]
    );
}

/// **RFC-083 T2: a terminal's colors are resolved from the palette when it is drawn,** so changing the
/// palette (`Ctrl+Alt+C` after a changed `base`) recolors what is on screen *and* what is in
/// scrollback, for each of the three themes, with nothing re-fed.
#[test]
fn a_changed_palette_recolors_what_is_on_screen_and_in_scrollback() {
    use alacritty_terminal::grid::Scroll;
    use tekstide_core::config::BuiltInTheme;
    let mut term = cursor_term(5, 20);
    for line in 0..30 {
        feed(
            &mut term,
            format!("\x1b[31mred {line}\x1b[0m plain\r\n").as_bytes(),
        );
    }
    for scrolled in [false, true] {
        term.scroll_display(if scrolled {
            Scroll::Delta(10)
        } else {
            Scroll::Bottom
        });
        let mut reds = Vec::new();
        for theme in BuiltInTheme::ALL {
            let palette = theme.terminal_palette();
            let rows = styled_runs(&term, 5, 20, &palette);
            let red_rows: Vec<&Vec<Run>> = rows
                .iter()
                .filter(|row| row[0].text.starts_with("red"))
                .collect();
            assert!(
                red_rows.len() >= 3,
                "{}, scrolled {scrolled}: {} rows of text",
                theme.config_name(),
                red_rows.len()
            );
            for row in red_rows {
                assert_eq!(
                    row[0].fg,
                    rgb3(palette.named[1]),
                    "{}: Red",
                    theme.config_name()
                );
                let plain = row
                    .iter()
                    .find(|run| run.text.contains("plain"))
                    .expect("the plain text");
                assert_eq!(
                    plain.fg,
                    rgb3(palette.foreground),
                    "{}: the default foreground",
                    theme.config_name()
                );
            }
            reds.push(rgb3(palette.named[1]));
        }
        assert!(
            reds[0] != reds[1] && reds[1] != reds[2],
            "the three themes' Reds differ, so this test can tell them apart"
        );
    }
}
