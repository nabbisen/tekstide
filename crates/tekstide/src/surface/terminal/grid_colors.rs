//! RFC-017 PR-017-E: split out of `terminal.rs` specifically so the
//! colour-scan exemption (`shell::tests::no_raw_color_construction_anywhere_in_the_crate`)
//! can narrow to exactly this file rather than staying a claim about
//! `terminal.rs` as a whole. That file now has chrome
//! ([`super::session_bar`]) with real theme colours; this one still has
//! exactly one kind of colour construction -- the grid cell's own,
//! PTY-determined colour, which cannot come from `state.theme` because
//! it is not a chrome role at all (RFC-016's grid exception, applied to
//! colour rather than text). See `is_scan_exempt`'s own comment for the
//! full reasoning, confirmed correct by review 148 and expected, by that
//! same response, to move exactly here once chrome existed.

use alacritty_terminal::event::VoidListener;
use alacritty_terminal::term::Term;
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::vte::ansi::{Color as CellColor, NamedColor};

use iced::widget::text::Span;
use iced::widget::{column, rich_text};
use iced::{Border, Color, Element};

use super::TerminalPane;

/// The terminal's default text color, and so the cursor's block (RFC-083 F9: the cursor does not wait
/// for the theme's terminal roles; it is the color the text beside it is drawn in today).
pub(super) const DEFAULT_FOREGROUND: [f32; 3] = [0.85, 0.85, 0.85];

/// One cell of the visible grid, as drawn.
struct GridCell {
    c: char,
    rgb: [f32; 3],
}

/// The visible grid, row by row and in column order: `rows[r][c]` is the cell in visible row `r`,
/// column `c`. A row's position is its grid line plus the scrolled-back offset, so a scrolled view
/// shows the lines it is showing and nothing else.
fn grid_cells(term: &Term<VoidListener>, row_count: usize) -> Vec<Vec<GridCell>> {
    let content = term.renderable_content();
    let colors = content.colors;
    let offset = content.display_offset as i32;

    let mut rows: Vec<Vec<GridCell>> = (0..row_count).map(|_| Vec::new()).collect();
    for indexed in content.display_iter {
        let row = indexed.point.line.0 + offset;
        if row < 0 || row as usize >= row_count {
            continue;
        }
        rows[row as usize].push(GridCell {
            c: indexed.cell.c,
            rgb: resolve_color(indexed.cell.fg, colors),
        });
    }
    rows
}

/// Groups each visible row's cells into runs of consecutive identical
/// resolved foreground colour, using the same `renderable_content()`/
/// `Colors` API a real renderer uses -- ported from the RFC-014 spike's
/// `styled_rows`, unchanged in shape.
///
/// Terminal resize handoff: `row_count` is the pane's own current row
/// count ([`TerminalPane::dimensions`]), not the global `ROWS`
/// constant -- a resized pane must render at its own real size, not the
/// launch-time default every pane used to share.
pub(super) fn styled_rows(
    term: &Term<VoidListener>,
    row_count: usize,
) -> Vec<Vec<(String, [f32; 3])>> {
    grid_cells(term, row_count)
        .into_iter()
        .map(|cells| {
            let mut runs: Vec<(String, [f32; 3])> = Vec::new();
            for cell in cells {
                match runs.last_mut() {
                    Some((text, last_rgb)) if *last_rgb == cell.rgb => text.push(cell.c),
                    _ => runs.push((cell.c.to_string(), cell.rgb)),
                }
            }
            runs
        })
        .collect()
}

/// The cells the cursor covers: one, or two when a double-width character is under it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct CursorCells {
    /// The visible row.
    pub row: usize,
    /// The first column it covers.
    pub first_column: usize,
    /// 1, or 2 for a double-width character.
    pub width: usize,
}

/// RFC-083 F9: where the emulator says the next character goes, as visible cells; `None` when that
/// point is not in the visible grid -- scrolled back out of view, or outside the pane after a resize.
///
/// The emulator's own cursor point is in grid lines, so the visible row is that line plus the
/// scrolled-back offset. The shape the emulator reports is **not** read: the filter blocks
/// `set_mode` and `set_cursor_style` (RFC-009), so no program can hide the cursor or change it, and
/// it is always a block.
pub(super) fn cursor_cells(
    term: &Term<VoidListener>,
    row_count: usize,
    column_count: usize,
) -> Option<CursorCells> {
    let content = term.renderable_content();
    let point = content.cursor.point;
    let row = point.line.0 + content.display_offset as i32;
    if row < 0 || row as usize >= row_count || point.column.0 >= column_count {
        return None;
    }
    let first_column = point.column.0;
    // A cursor on the spacer half of a wide character is already moved to its first half by the
    // emulator, so the first half's own flag is the one to read.
    let wide = term.grid()[point].flags.contains(Flags::WIDE_CHAR);
    let width = if wide && first_column + 1 < column_count {
        2
    } else {
        1
    };
    Some(CursorCells {
        row: row as usize,
        first_column,
        width,
    })
}

/// A stretch of one row drawn the same way.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Run {
    pub text: String,
    pub rgb: [f32; 3],
    /// This stretch is the cursor's cell or cells, and is drawn as the cursor.
    pub cursor: bool,
}

/// [`styled_rows`] with the cursor's cells split out as their own runs, so the view can draw them
/// differently. A row with no cursor in it comes out exactly as [`styled_rows`] gives it.
pub(super) fn styled_runs(
    term: &Term<VoidListener>,
    row_count: usize,
    column_count: usize,
) -> Vec<Vec<Run>> {
    let cursor = cursor_cells(term, row_count, column_count);
    grid_cells(term, row_count)
        .into_iter()
        .enumerate()
        .map(|(row, cells)| {
            let covered = cursor
                .filter(|c| c.row == row)
                // A cursor cell this row does not have is not drawn.
                .filter(|c| c.first_column + c.width <= cells.len())
                .map(|c| c.first_column..c.first_column + c.width);
            let mut runs: Vec<Run> = Vec::new();
            for (column, cell) in cells.into_iter().enumerate() {
                let under_cursor = covered
                    .as_ref()
                    .is_some_and(|range| range.contains(&column));
                match runs.last_mut() {
                    // The cursor's own cells stay together (a double-width character's two), and
                    // other cells join a run only when it is not the cursor's and has their color.
                    Some(last)
                        if last.cursor == under_cursor
                            && (under_cursor || last.rgb == cell.rgb) =>
                    {
                        last.text.push(cell.c);
                    }
                    _ => runs.push(Run {
                        text: cell.c.to_string(),
                        rgb: cell.rgb,
                        cursor: under_cursor,
                    }),
                }
            }
            runs
        })
        .collect()
}

/// How one run is drawn. The cursor in the terminal that has the keyboard is a filled block in
/// [`DEFAULT_FOREGROUND`] with its character in `window_background`, so it is never less readable than
/// the text beside it; in any other terminal it is a hollow box, one pixel wide, in the same color,
/// with the character as it was.
pub(super) fn run_span(run: Run, keyboard: bool, window_background: Color) -> Span<'static, ()> {
    let default_foreground = Color::from_rgb(
        DEFAULT_FOREGROUND[0],
        DEFAULT_FOREGROUND[1],
        DEFAULT_FOREGROUND[2],
    );
    let own = Color::from_rgb(run.rgb[0], run.rgb[1], run.rgb[2]);
    let span = Span::new(run.text);
    match (run.cursor, keyboard) {
        (false, _) => span.color(own),
        (true, true) => span.color(window_background).background(default_foreground),
        (true, false) => span.color(own).border(Border {
            color: default_foreground,
            width: 1.0,
            radius: 0.0.into(),
        }),
    }
}

/// The pane's rendered content only -- takes no `&shell::State`, no
/// theme role beyond the monospace font size, and cannot reach
/// `state.modal` or chrome, the same shape `surface::board::view` uses.
/// Untrusted PTY bytes render as data (RFC-016's grid exception): no
/// `text_safety::quote_untrusted` call here, deliberately -- escaping
/// would corrupt the grid the way it must not for `surface::board`'s
/// trusted-chrome fields.
///
/// **The cursor (RFC-083 F9).** `keyboard` says whether this pane is the terminal that has the keyboard
/// (the shell's `active_terminal_focus`); `window_background` is the color its block's character is
/// drawn in. Both are the caller's, like the font size: this module reads no shell state.
pub fn view<'a, Message: 'a>(
    pane: &TerminalPane,
    font_size: f32,
    keyboard: bool,
    window_background: Color,
) -> Element<'a, Message> {
    let (row_count, column_count) = pane.dimensions();
    let rows = styled_runs(&pane.term, row_count as usize, column_count as usize);
    column(
        rows.into_iter()
            .map(|runs| {
                let spans: Vec<Span<'static, ()>> = runs
                    .into_iter()
                    .map(|run| run_span(run, keyboard, window_background))
                    .collect();
                rich_text(spans)
                    .size(font_size)
                    .line_height(super::font_metrics::grid_line_height())
                    .font(iced::Font::MONOSPACE)
                    .into()
            })
            .collect::<Vec<Element<'a, Message>>>(),
    )
    .into()
}

/// Standard ANSI 16-colour fallback palette, used when `Term`'s `Colors`
/// table has no override for a given named colour -- true for every
/// colour here, since nothing seeds a palette in this slice (theme
/// integration for terminal colours is unscoped, same simplification
/// the spike recorded). Indexed colours beyond 0-15 fall back to the
/// default foreground; full 256-colour resolution is out of scope here,
/// recorded as a known limitation rather than silently implied complete.
fn resolve_color(color: CellColor, colors: &alacritty_terminal::term::color::Colors) -> [f32; 3] {
    let named_fallback = |named: NamedColor| -> [f32; 3] {
        match named {
            NamedColor::Black => [0.0, 0.0, 0.0],
            NamedColor::Red => [0.80, 0.0, 0.0],
            NamedColor::Green => [0.0, 0.75, 0.0],
            NamedColor::Yellow => [0.80, 0.80, 0.0],
            NamedColor::Blue => [0.30, 0.55, 1.0],
            NamedColor::Magenta => [0.75, 0.0, 0.75],
            NamedColor::Cyan => [0.0, 0.75, 0.75],
            NamedColor::White => [0.85, 0.85, 0.85],
            NamedColor::BrightBlack => [0.4, 0.4, 0.4],
            NamedColor::BrightRed => [1.0, 0.3, 0.3],
            NamedColor::BrightGreen => [0.3, 1.0, 0.3],
            NamedColor::BrightYellow => [1.0, 1.0, 0.3],
            NamedColor::BrightBlue => [0.5, 0.7, 1.0],
            NamedColor::BrightMagenta => [1.0, 0.4, 1.0],
            NamedColor::BrightCyan => [0.4, 1.0, 1.0],
            NamedColor::BrightWhite => [1.0, 1.0, 1.0],
            NamedColor::Foreground => DEFAULT_FOREGROUND,
            _ => DEFAULT_FOREGROUND,
        }
    };

    match color {
        CellColor::Spec(rgb) => [
            f32::from(rgb.r) / 255.0,
            f32::from(rgb.g) / 255.0,
            f32::from(rgb.b) / 255.0,
        ],
        CellColor::Named(named) => colors[named]
            .map(|rgb| {
                [
                    f32::from(rgb.r) / 255.0,
                    f32::from(rgb.g) / 255.0,
                    f32::from(rgb.b) / 255.0,
                ]
            })
            .unwrap_or_else(|| named_fallback(named)),
        CellColor::Indexed(index) if index < 16 => named_fallback(named_color_from_index(index)),
        CellColor::Indexed(_) => DEFAULT_FOREGROUND,
    }
}

fn named_color_from_index(index: u8) -> NamedColor {
    match index {
        0 => NamedColor::Black,
        1 => NamedColor::Red,
        2 => NamedColor::Green,
        3 => NamedColor::Yellow,
        4 => NamedColor::Blue,
        5 => NamedColor::Magenta,
        6 => NamedColor::Cyan,
        7 => NamedColor::White,
        8 => NamedColor::BrightBlack,
        9 => NamedColor::BrightRed,
        10 => NamedColor::BrightGreen,
        11 => NamedColor::BrightYellow,
        12 => NamedColor::BrightBlue,
        13 => NamedColor::BrightMagenta,
        14 => NamedColor::BrightCyan,
        _ => NamedColor::BrightWhite,
    }
}
