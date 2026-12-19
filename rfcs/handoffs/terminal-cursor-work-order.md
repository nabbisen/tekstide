# Work order: the terminal's cursor (open list F9)

**Ordered 2026-12-19, by the reviewer, on the owner's decision of the same day: the cursor first,
right after the release under preparation, before the rest of RFC-083's T0.**

**Start when the release is cut, not before.** Until then, this order waits.

Read first:
- RFC-083, *Decided 2026-12-19: D8, U9 and the cursor*;
- review 751's inventory, §1.4 and §2.

Report as one review request, with its own number.

## What it does

1. **A block at the terminal's cursor**, where the emulator says the next character goes (its
   renderable content's cursor point), in the visible rows.
   - **Not drawn when that point is not visible:** scrolled back, or outside the pane after a
     resize.
   - **A wide character under the cursor:** the block covers both of its cells.
2. **The terminal that has the keyboard** draws a filled block. **Any other terminal pane** draws a
   hollow box, one pixel wide, of the same color. Which pane has the keyboard is the shell's existing
   focus state, not a new one.
3. **Color.**
   - The block is the terminal's default text color, today `DEFAULT_FOREGROUND` in `grid_colors.rs`.
     The character under it is drawn in the window's `background`.
   - **No new configuration key, and no new theme role:** RFC-083's T0 adds the terminal's roles
     later, the cursor's with them.
4. **Always shown, never blinking, always a block.** The filter blocks `set_mode` and
   `set_cursor_style` (RFC-009), so no program can hide it or change its shape. **Do not unblock
   them in this order.**
5. **The book.** In *What works today*, *Terminals*, the first item of *What the terminal does not
   draw yet* ("No cursor.") is removed. A sentence says what the cursor is: a block where the next
   character goes, hollow when the terminal does not have the keyboard, and not changeable by a
   program. **Give me the text, and I write it.**

## How

- **The means are yours.** If `rich_text` cannot draw a block behind one character, say so before
  building around it, with what you would use instead.
- **Tests, at the cheapest level that can show each property** (the GUI test pyramid):
  - the cell the block covers, given a cursor point, a wide character, a scrolled view and a
    resize;
  - filled when focused, hollow when not;
  - nothing drawn when the point is not visible.
- **One capture,** in a nested session with a throwaway project and state: a prompt with the cursor,
  and a second pane showing the hollow box.

## Evidence

- The changed files.
- The tests, named.
- `cargo fmt --check`, plus clippy and the tests of `tekstide`, through the heat guard, with
  durations and peaks.
- CI at the full sha.
- The capture's path.
