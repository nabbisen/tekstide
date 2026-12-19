# Work order: "color", not "colour", in what users read

**Ordered 2026-12-19, by the reviewer, on the owner's preference of the same day:** *"my preferred
wording is 'color' instead of 'colour'."* The book, the README and the roadmap were changed in the
reviewer's commit of the same day. This order covers the product's own text, which is yours.

Report as one review request, with its own number.

## The change

1. **`crates/tekstide/locales/en.ftl`,** two messages. Change the word and nothing else:
   - `[not-a-string-colour]`: `It must be a color in quotes, such as "#1E1E24".`
   - `[colour-malformed]`: `It is not a color; write # and six hex digits, such as "#1E1E24".`
2. **Any other text a user can read** that says "colour": a message built in code, a dialog, a
   label, the board. Find them with `git grep -n -i colour -- crates`, and change only the
   user-visible ones.

## Not changed, and why

- **Identifiers:** the type `Colour`, the message ids such as `colour-malformed`, and test names. No
  user reads them. Renaming them is churn, with no one to serve.
- **Code comments,** for the same reason. New comments may use "color".
- **`pl.ftl`:** Polish, not affected.
- **The `CHANGELOG`'s released sections:** they stay as they shipped.

## Evidence

- The `grep` count before and after, user-visible occurrences only.
- `cargo fmt --check`, and the tests of `tekstide` that read these messages, through the heat guard.
