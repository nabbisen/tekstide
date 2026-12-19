# Work order: RFC-083, T0's inventory

**Ordered 2026-12-19, by the reviewer, on the owner's acceptance of RFC-083 the same day.** Read
`rfcs/accepted/083-themes-and-a-theme-switcher.md` first: *What exists*, T0, T6 and *Verified on
acceptance*.

**Reading and listing only.**
- No product code changes, and no build is needed.
- The release under preparation is not touched.

Report as one review request, with its own number. The inventory goes in a new file,
`rfcs/handoffs/083-theme-inventory.md`.

## What to list

1. **Every colour Tekstide draws, and where it comes from.** For each place, give the file and the
   line, and one of:
   - a theme role (which one);
   - a colour fixed in code (its value);
   - `iced`'s default style, because Tekstide sets none. Name the widget: the scrollbar is known;
     look for the others (text inputs, buttons, pick lists, tooltips, the caret, the selection, …).

   The scan test `no_raw_color_construction_anywhere_in_the_crate` covers raw constructions only.
   An `iced` default draws without one, so read the widgets, not only the scan.
2. **The terminal.**
   - Confirm or correct, from the code: the grid has no background of its own; its text colours are
     `resolve_color`'s fixed values; cell backgrounds and the reverse-video flag are not drawn
     (open list U8 and F8).
   - **Run it once, on a throwaway build in a nested session, with a light `[theme]`** (the
     configuration page's own advice: `background`, `foreground`, `surface_elevated` and
     `border_focused` set light). One capture of a shell prompt and of `ls --color`. **This is the
     one run in this order.** It turns U8 from "found by reading" into seen, or corrects it.
3. **Every place a colour carries meaning** (RFC-083, T6): a trust state, a warning, a pending
   approval, an error, a focused or selected item, a refusal. For each, say whether **words** say
   the same thing on screen. **A place where colour alone carries meaning is the finding this list
   exists for.**

## What to report

- The three lists, with their counts, each **counted by `grep` at the time of writing**, not
  estimated.
- For item 2, the capture's path, and what it shows.
- Anything that does not fit T0 as written. Say it; do not fix it.

For the one run in item 2: the heat guard, the nested session, and a throwaway project and state
directory, as the rules say.
