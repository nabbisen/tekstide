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

//!
//! **RFC-083 T0 (review 758): the terminal draws with its own palette**
//! ([`TerminalPalette`], `tekstide-core`), not with the window's colors and not with a table in
//! this file. A cell's foreground and background each resolve through it; the terminal's background
//! is painted behind the rows; a cell on any other background draws it; reverse video swaps the two;
//! hidden text draws a space. Bold, dim and underline are type, not color, and stay undrawn (F10).

use alacritty_terminal::event::VoidListener;
use alacritty_terminal::term::Term;
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::vte::ansi::{Color as CellColor, NamedColor};

use crate::theme::Element;
use iced::widget::text::Span;
use iced::widget::{column, container, rich_text};
use iced::{Background, Border, Color, Length};
use tekstide_core::config::{Colour, TerminalPalette};

use super::TerminalPane;

/// A palette color as the `[r, g, b]` the grid carries (the grid is opaque: alpha is not used).
fn rgb(colour: Colour) -> [f32; 3] {
    [colour.r, colour.g, colour.b]
}

fn color_of(rgb: [f32; 3]) -> Color {
    Color::from_rgb(rgb[0], rgb[1], rgb[2])
}

/// One cell of the visible grid, as drawn: its character, and its two resolved colors with reverse
/// video already applied.
struct GridCell {
    c: char,
    fg: [f32; 3],
    bg: [f32; 3],
}

/// The visible grid, row by row and in column order: `rows[r][c]` is the cell in visible row `r`,
/// column `c`. A row's position is its grid line plus the scrolled-back offset, so a scrolled view
/// shows the lines it is showing and nothing else.
///
/// - **Reverse video** swaps the two resolved colors (with default colors: the terminal's background
///   on its default foreground).
/// - **Hidden text** is a space in the cell's own background; the cell keeps its width (a
///   double-width character and its spacer become two spaces).
fn grid_cells(
    term: &Term<VoidListener>,
    row_count: usize,
    palette: &TerminalPalette,
) -> Vec<Vec<GridCell>> {
    let content = term.renderable_content();
    let offset = content.display_offset as i32;

    let mut rows: Vec<Vec<GridCell>> = (0..row_count).map(|_| Vec::new()).collect();
    for indexed in content.display_iter {
        let row = indexed.point.line.0 + offset;
        if row < 0 || row as usize >= row_count {
            continue;
        }
        let cell = indexed.cell;
        let (mut fg, mut bg) = (
            resolve_color(cell.fg, palette),
            resolve_color(cell.bg, palette),
        );
        if cell.flags.contains(Flags::INVERSE) {
            std::mem::swap(&mut fg, &mut bg);
        }
        let c = if cell.flags.contains(Flags::HIDDEN) {
            ' '
        } else {
            cell.c
        };
        rows[row as usize].push(GridCell { c, fg, bg });
    }
    rows
}

/// Groups each visible row's cells into runs of consecutive identical resolved foreground color,
/// for reading a row's text and its text colors (the backgrounds are [`styled_runs`]'s).
///
/// Terminal resize handoff: `row_count` is the pane's own current row
/// count ([`TerminalPane::dimensions`]), not the global `ROWS`
/// constant -- a resized pane must render at its own real size, not the
/// launch-time default every pane used to share.
pub(super) fn styled_rows(
    term: &Term<VoidListener>,
    row_count: usize,
) -> Vec<Vec<(String, [f32; 3])>> {
    grid_cells(term, row_count, &TerminalPalette::default())
        .into_iter()
        .map(|cells| {
            let mut runs: Vec<(String, [f32; 3])> = Vec::new();
            for cell in cells {
                match runs.last_mut() {
                    Some((text, last_rgb)) if *last_rgb == cell.fg => text.push(cell.c),
                    _ => runs.push((cell.c.to_string(), cell.fg)),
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

/// A stretch of one row drawn the same way: one foreground, one background.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Run {
    pub text: String,
    pub fg: [f32; 3],
    /// The resolved background. When it is the terminal's own background the run draws none.
    pub bg: [f32; 3],
    /// This stretch is the cursor's cell or cells, and is drawn as the cursor. Its `fg` and `bg` are
    /// the first cell's own.
    pub cursor: bool,
}

/// Each visible row as runs, with the cursor's cells split out as their own runs, so the view can draw
/// them differently. A run is cells of one foreground and one background (and never mixes the cursor's
/// cells with others).
pub(super) fn styled_runs(
    term: &Term<VoidListener>,
    row_count: usize,
    column_count: usize,
    palette: &TerminalPalette,
) -> Vec<Vec<Run>> {
    let cursor = cursor_cells(term, row_count, column_count);
    grid_cells(term, row_count, palette)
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
                    // other cells join a run only when it is not the cursor's and has their colors.
                    Some(last)
                        if last.cursor == under_cursor
                            && (under_cursor || (last.fg == cell.fg && last.bg == cell.bg)) =>
                    {
                        last.text.push(cell.c);
                    }
                    _ => runs.push(Run {
                        text: cell.c.to_string(),
                        fg: cell.fg,
                        bg: cell.bg,
                        cursor: under_cursor,
                    }),
                }
            }
            runs
        })
        .collect()
}

/// How one run is drawn, in the terminal's own colors (`palette`).
///
/// - **An ordinary run:** its foreground; its background only if that is not the terminal's own
///   (which is painted behind every row already).
/// - **The cursor in the terminal that has the keyboard:** a filled block in the default foreground,
///   with its character in the terminal's background, so it is never less readable than the text
///   beside it.
/// - **The cursor in any other terminal:** a hollow box, one pixel of the default foreground, over
///   the cell's own background, with the character as it was.
pub(super) fn run_span(run: Run, keyboard: bool, palette: &TerminalPalette) -> Span<'static, ()> {
    let default_foreground = color_of(rgb(palette.foreground));
    let terminal_background = color_of(rgb(palette.background));
    let text = color_of(run.fg);
    let own_background = (run.bg != rgb(palette.background)).then(|| color_of(run.bg));
    let span = Span::new(run.text);
    match (run.cursor, keyboard) {
        (false, _) => span.color(text).background_maybe(own_background),
        (true, true) => span
            .color(terminal_background)
            .background(default_foreground),
        (true, false) => span
            .color(text)
            .background_maybe(own_background)
            .border(Border {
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
/// **The terminal's colors (RFC-083 T0, T2).** The rows are painted on the terminal's own background
/// ([`TerminalPalette`]), whatever the window's is; the session bar and buttons above them are not
/// part of this view and stay on the window's. **`palette` is the caller's, like the font size:** the
/// chosen built-in theme's (`Theme::terminal_palette`), and the `[theme]` color keys never reach it.
///
/// **The cursor (RFC-083 F9).** `keyboard` says whether this pane is the terminal that has the keyboard
/// (the shell's `terminal_with_the_keyboard`); it is the caller's, like the font size: this module
/// reads no shell state.
pub fn view<'a, Message: 'a>(
    pane: &TerminalPane,
    font_size: f32,
    keyboard: bool,
    palette: &TerminalPalette,
) -> Element<'a, Message> {
    let (row_count, column_count) = pane.dimensions();
    let rows = styled_runs(
        &pane.term,
        row_count as usize,
        column_count as usize,
        palette,
    );
    let ground = terminal_ground(palette);
    container(column(
        rows.into_iter()
            .map(|runs| {
                let spans: Vec<Span<'static, ()>> = runs
                    .into_iter()
                    .map(|run| run_span(run, keyboard, palette))
                    .collect();
                rich_text(spans)
                    .size(font_size)
                    .line_height(super::font_metrics::grid_line_height())
                    .font(iced::Font::MONOSPACE)
                    .into()
            })
            .collect::<Vec<Element<'a, Message>>>(),
    ))
    .width(Length::Fill)
    .style(move |_| ground)
    .into()
}

/// What is painted behind the rows: the terminal's own background (RFC-083 T0), whatever the window's is.
pub(super) fn terminal_ground(palette: &TerminalPalette) -> container::Style {
    container::Style {
        background: Some(Background::Color(color_of(rgb(palette.background)))),
        ..container::Style::default()
    }
}

/// A cell color to the terminal's own palette (RFC-083 T0).
///
/// | The cell's color | Drawn as |
/// | --- | --- |
/// | named 0-15, or indexed 0-15 | the palette's named color |
/// | `Foreground`, `BrightForeground`, `DimForeground`, `Cursor` | the default foreground |
/// | `Background` | the terminal's background |
/// | a `Dim...` named color | its ordinary color (dim is type, F10, not T0) |
/// | indexed 16-231 | xterm's 6x6x6 cube, levels `0, 95, 135, 175, 215, 255` |
/// | indexed 232-255 | xterm's gray ramp, `8 + 10 * (n - 232)` |
/// | `#RRGGBB` | as asked |
///
/// `Term`'s own color table is not read: nothing in the product can set it (the filter does not
/// forward `set_color`), so it only ever holds nothing.
pub(super) fn resolve_color(color: CellColor, palette: &TerminalPalette) -> [f32; 3] {
    let named = |index: usize| rgb(palette.named[index]);
    match color {
        CellColor::Spec(spec) => [
            f32::from(spec.r) / 255.0,
            f32::from(spec.g) / 255.0,
            f32::from(spec.b) / 255.0,
        ],
        CellColor::Named(name) => match name {
            NamedColor::Black | NamedColor::DimBlack => named(0),
            NamedColor::Red | NamedColor::DimRed => named(1),
            NamedColor::Green | NamedColor::DimGreen => named(2),
            NamedColor::Yellow | NamedColor::DimYellow => named(3),
            NamedColor::Blue | NamedColor::DimBlue => named(4),
            NamedColor::Magenta | NamedColor::DimMagenta => named(5),
            NamedColor::Cyan | NamedColor::DimCyan => named(6),
            NamedColor::White | NamedColor::DimWhite => named(7),
            NamedColor::BrightBlack => named(8),
            NamedColor::BrightRed => named(9),
            NamedColor::BrightGreen => named(10),
            NamedColor::BrightYellow => named(11),
            NamedColor::BrightBlue => named(12),
            NamedColor::BrightMagenta => named(13),
            NamedColor::BrightCyan => named(14),
            NamedColor::BrightWhite => named(15),
            NamedColor::Foreground
            | NamedColor::BrightForeground
            | NamedColor::DimForeground
            | NamedColor::Cursor => rgb(palette.foreground),
            NamedColor::Background => rgb(palette.background),
        },
        CellColor::Indexed(index) => match index {
            0..=15 => named(usize::from(index)),
            16..=231 => {
                // xterm's cube: index 16 + 36 r + 6 g + b, each level 0 or 55 + 40 n.
                const LEVELS: [u8; 6] = [0, 95, 135, 175, 215, 255];
                let cube = usize::from(index - 16);
                let level = |n: usize| f32::from(LEVELS[n]) / 255.0;
                [level(cube / 36), level(cube / 6 % 6), level(cube % 6)]
            }
            232..=255 => {
                let gray = f32::from(8 + 10 * (index - 232)) / 255.0;
                [gray, gray, gray]
            }
        },
    }
}

/// The measurement's one call into the run builder: the number of spans a pane of this size comes to.
#[cfg(test)]
pub(super) fn cost_measurement_call(
    term: &Term<VoidListener>,
    row_count: usize,
    column_count: usize,
) -> usize {
    styled_runs(term, row_count, column_count, &TerminalPalette::default())
        .iter()
        .map(Vec::len)
        .sum()
}
