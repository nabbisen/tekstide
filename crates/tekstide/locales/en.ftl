# RFC-016 PR-016-B: source-locale catalog.
#
# The source locale (`en`) is compiled into the binary (see
# `i18n::catalog`), so a missing or corrupt catalog file on disk can
# never make the application unusable -- this file only needs to exist
# at build time.
#
# Actual translations are content work, not this RFC's job (RFC-016
# §Non-Goals). These keys exist to prove the lookup, locale-selection,
# and fallback machinery works, not to cover a real UI -- RFC-015 has
# not been implemented yet, so there is no real UI to cover. Real
# surfaces add real keys as they are built.

app-title = Tekstide
project-board-title = Project Board

# RFC-016 PR-016-D: pluralization and interpolation are proved through one realistic key,
# `project-board-terminal-count` below (the proof used to be `blocked-automation-count`, removed
# in review 752 with the list it counted). The selector is the design constraint made concrete:
# `$count` may be a genuine number (plural-category selection applies) or one of `CountDisplay`'s
# three non-numeric states, expressed as literal string variants alongside the plural ones -- the
# same interpolation argument, the same key, no second API. `[one]` and `*[other]` deliberately
# use distinct wording ("terminal" vs. "terminals"), not the same shape with a number spliced in
# (response 125 Required 2).

# Review 752, item 2: what Restricted Mode refuses, said once on a Restricted project's row. It
# replaced `blocked-automation-count` and `project-board-blocked-automation-names`, which counted
# and named nine automations Tekstide does not have. Restricted Mode refuses two things today, each
# at its own place: an AI CLI run does not start (`agent/launch.rs`, in `tekstide-core`), and a mimlys
# task does not start or get an answer (`shell/mimlys.rs`, `project_is_trusted`, in the shell). A
# Trusted row shows nothing here.
project-board-restricted-refusal = No AI CLI run or mimlys task starts until you grant trust.

# RFC-015 PR-015-B: `status-bar-summary` covers both the two possible
# routes (a literal-variant selector, exactly `project-board-terminal-count`'s
# non-numeric branches) and a genuine plural count in one lookup, per
# the same one-key pattern PR-016-D established.
#
# RFC-015 PR-015-E: the Active Project Workspace's sidebar and main-area
# scaffolding for RFC-017/019/020 -- both zones are catalog-driven
# placeholders; `content-area-placeholder-title`/`-body` (PR-015-B's own
# placeholder, shown when no surface existed at all) are retired, since
# every route now has real scaffolding to show.
#
# RFC-053 D1: no string here names our own machinery. These three used to
# read "Sidebar", "Content Mode. RFC-019 adds ..." and "Terminal / Agent
# Immersion Mode. RFC-017 adds the terminal here." -- an internal RFC
# number, in the shipping product, as the first thing a user saw before
# launching a terminal. Now each says what the area is and what to do.
# `mod internal_identifiers` (i18n/enforcement.rs) refuses the pattern.
#
# RFC-067 D1: `sidebar-placeholder-title` (the first of the three above)
# is deleted, not reworded -- the sidebar is no longer a second thing
# the mode toggle governs, so there is no absence left for it to
# explain. Two placeholders remain below, not three.
main-area-content-mode-placeholder = Content mode. Open a project to see its files here.
main-area-terminal-mode-placeholder = Terminal mode. Nothing is running in this project yet. Start a terminal with the button below.

# RFC-040 PR-040-C: `mode_toggle_row`'s own two labels -- each names the
# mode a click switches *to*, not the mode currently showing.
main-area-switch-to-terminal-button = Switch to Terminal
main-area-switch-to-content-button = Switch to Content

status-bar-summary = { $route ->
    [project-board] Project Board
    [audit-view] Audit View
   *[active-project-workspace] Project Workspace
} | { $count ->
    [one] {$count} project
   *[other] {$count} projects
}

# Scaffolding for this slice's own layer-composition screenshot evidence
# only (see `shell.rs`'s module doc) -- not a real dialog. RFC-022 supplies
# real trusted dialogs. PR-015-C made it genuinely dismissible (Tab/
# Shift+Tab cycles Acknowledge/Dismiss, Enter or Escape closes it) so the
# modal-exclusivity and focus-trap properties have something real to
# exercise -- a placeholder that never closed could not prove either one.
layer-demo-modal-title = Layer Composition Demo
layer-demo-modal-body = This placeholder proves the modal layer renders above content, never inside it.
layer-demo-modal-acknowledge = Acknowledge
layer-demo-modal-dismiss = Dismiss
layer-demo-modal-dismiss-hint = Tab/Shift+Tab moves focus; Enter or Escape dismisses.

# RFC-018 PR-018-C: the real paste confirmation dialog. Rendered for
# every `RequiresConfirmation` decision -- today that is always a
# multi-line paste (`classify_paste`'s only path to this decision), so
# the body names line count, not paste class. `$line_count` pluralizes
# the same way `project-board-terminal-count` does. The dialog's own
# preview of the pasted content is untrusted text in trusted chrome
# (`text_safety::quote_untrusted`), rendered directly rather than
# through a catalog message -- the same division `surface::board::row_lines`
# already uses for untrusted project names.
paste-confirm-dialog-title = Confirm Paste
paste-confirm-dialog-body = { $line_count ->
    [one] This paste contains {$line_count} line. Allow it to reach the terminal?
   *[other] This paste contains {$line_count} lines. Allow it to reach the terminal?
}
paste-confirm-dialog-preview-truncated = (preview truncated)
paste-confirm-dialog-accept = Paste
paste-confirm-dialog-reject = Cancel
paste-confirm-dialog-hint = Tab/Shift+Tab moves focus; Enter activates; Escape always cancels.
# RFC-081 work order, 743: one more hint line in every modal whose body the keys
# scroll (all but the folder browser and the recovery offer, whose rows `Up`/`Down`
# move and whose view follows the highlight). Shown whether or not the text overflows.
modal-hint-scroll = Page Up/Page Down and Home/End scroll the text.

# RFC-015 PR-015-D: the Project Board surface. Empty-state keys are
# catalog-driven purely from `Option::is_some()` -- no core change
# needed, unlike the CountDisplay/attention keys below, which select on
# a real enum the view model already exposes. Never used to render
# `tekstide-core`'s own pre-baked English for these three strings
# (`ProjectBoardEmptyState`'s fields exist but are not read).
project-board-empty-heading = No projects yet
# 0.12.1: `project-board-empty-primary-action` ("Add Project") and
# `-secondary-action` ("Open from path") were rendered as plain `text()`
# widgets naming two actions that do not exist -- there is no in-app way
# to add a project, and both labels were inert from the day they landed.
# Replaced with what is actually true. The keys are gone rather than
# reworded so nothing can render them again by accident; the matching
# fields on `tekstide-core`'s `ProjectBoardEmptyState` still hold the old
# pre-baked English and are still never read (RFC-038 owns removing them).
#
# Release gate finding, 0.13.0: reworded from an imperative primary
# instruction ("To open a project, start Tekstide with its path:") to an
# explicit alternative, now that it renders *after* the path field and
# Browse button rather than before them -- see `board.rs`'s own comment
# at this key's call site.
project-board-empty-open-a-project = You can also open a project from the command line:
project-board-empty-command-example = tekstide /path/to/project
# RFC-038 PR-038-A: the field itself. Focused on arrival at an empty
# board -- see `board.rs`'s own doc for why this is not an
# `iced::widget::text_input` (this project routes every keystroke
# through one reviewed router; a second, widget-internal capture path
# would bypass it).
# RFC-038 PR-038-B: renamed from `project-board-empty-path-field-label` --
# `path_field_section` now renders this on the populated board too
# (`Ctrl+Alt+O`, the second-project case), where "empty" no longer
# describes the board it's showing on.
project-board-path-field-label = Type a project path and press Enter ({ $primary }+V to paste):

# RFC-038 PR-038-G: the folder browser's own visible control -- a real,
# clickable button, not only the `Ctrl+Alt+B` accelerator, per D1's
# overturn (a typed path is not an acceptable primary way to choose a
# folder).
project-board-browse-button = Browse...

# RFC-038 PR-038-D: the one-key-reopen button on a remembered-but-closed
# project's own row.
project-board-recent-open-button = Open

# The open project's card has no button -- it is already open -- so it says so
# rather than being the one card that looks broken.
project-board-active-marker = Open now

# A project that is not open has no session to count. One badge says so, instead
# of five that each say "unknown" (review 424, B1).
project-board-not-open = Not open: counts appear once it is opened

# RFC-039 D1: the tab strip's own permanent leftmost entry, always
# present -- the visible route back to the Project Board (workflow 5),
# alongside the pre-existing `Ctrl+Alt+P` accelerator.
project-tab-strip-home = Projects

# RFC-039 PR-039-C: the close control on every project tab -- never on
# the permanent home tab above, which is not a project to close. A
# symbol, not a word, so it reads the same regardless of locale; still
# routed through the catalog rather than a Rust literal, the same
# "nothing user-visible bypasses en.ftl" discipline every other tab
# strip label already follows.
project-tab-strip-close = ×

# RFC-038 PR-038-A: `$reason` is a compile-time symbol
# (`PathFieldError`'s own shape), the same division of labour
# `terminal-launch-refused` already uses -- never the error's Rust
# `Debug` text. `$path` is the user's own typed/pasted text, bounded and
# escaped (`shell::path_field_error_text`) before it ever reaches this
# key, per `what-a-path-field-must-not-trust.md` §1/§3.
project-board-path-field-error = { $reason ->
    [does-not-exist] Couldn't open { $path } — that folder doesn't exist.
    [not-directory] Couldn't open { $path } — that isn't a folder.
    [permission-denied] Couldn't open { $path } — permission denied.
    [cannot-read-folder] Couldn't open { $path } — the folder couldn't be read.
   *[symlink-ambiguous] Couldn't open { $path } — its real location through a symlink is ambiguous.
}

# Every `project-board-*-count` key below shares one
# vocabulary for `CountDisplay`'s three non-numeric states
# (`not_implemented`/`unavailable`/`unknown`) -- learned once, reused
# everywhere a `CountDisplay` needs a selector. `CountDisplay::label()` is
# never called for any of these (response 130's explicit decision,
# `surface/board.rs`'s module doc) -- these keys are the alternative
# that makes "never render Unavailable/NotImplemented as 0" a property
# of real CLDR plural selection, not a string comparison to `label()`'s
# output.
project-board-branch-status = { $status ->
    [not_implemented] branch: not implemented
    [unavailable] branch: not available
    [detached] branch: detached
    [unknown] branch: unknown
   *[other] branch: {$status}
}

project-board-terminal-count = { $count ->
    [not_implemented] terminals: not implemented
    [unavailable] terminals: not available
    [unknown] terminals: unknown
    [one] {$count} terminal
   *[other] {$count} terminals
}

project-board-agent-run-count = { $count ->
    [not_implemented] agent runs: not implemented
    [unavailable] agent runs: not available
    [unknown] agent runs: unknown
    [one] {$count} agent run
   *[other] {$count} agent runs
}

project-board-approval-count = { $count ->
    [not_implemented] approvals: not implemented
    [unavailable] approvals: not available
    [unknown] approvals: unknown
    [one] {$count} pending approval
   *[other] {$count} pending approvals
}

project-board-review-count = { $count ->
    [not_implemented] reviews: not implemented
    [unavailable] reviews: not available
    [unknown] reviews: unknown
    [one] {$count} review
   *[other] {$count} reviews
}

# RFC-053 D6: this counts open editor buffers with unsaved edits
# (`runtime_summary.dirty_files`), a different fact from the status bar's
# "N changed" (what Git reports). The two used to read "dirty files" and
# "changed" on adjacent surfaces. The key name is unchanged; only the
# words say what is counted.
project-board-dirty-file-count = { $count ->
    [not_implemented] unsaved files: not implemented
    [unavailable] unsaved files: not available
    [unknown] unsaved files: unknown
    [one] {$count} unsaved file
   *[other] {$count} unsaved files
}

project-board-attention = { $attention ->
    [risk] Risk
    [approval_needed] Approval needed
    [review] Review
    [failed] Failed
    [running] Running
    [dirty] Unsaved edits
   *[calm] Calm
}

# RFC-047 PR-047-B, D3: appears only while `AuditHealth::status()` is
# `Degraded` -- absent the rest of the time, per §2 of the risk document
# ("do not tell the user something is fine" applies the same direction
# in reverse: a permanent line is how a surface stops being read, so a
# line that is not permanent is what a real signal looks like). Does not
# name the technical `AuditStoreErrorReason` -- that detail is the
# `[audit]`-prefixed stderr line PR-047-A already writes; this line is
# for someone who is not reading a terminal.
project-board-audit-degraded = Audit: not recording. Recent actions may be missing from the record.

# RFC-047 PR-047-B response 358 R1, §3.1 of the risk document: the
# collision case, and its own line, not the generic degraded line
# above. Reached when a resume/recover already returned a working
# store (recording *is* working) but writing the recovery's own record
# of that event could not be confirmed -- "not recording" would be
# false there, since the store works; the honest claim is narrower
# than that. Shown together with `project-board-audit-recovered-resumed`
# or `project-board-audit-recovered-quarantined`, never with
# `project-board-audit-degraded`.
project-board-audit-recovery-not-confirmed = Audit: recording again, but this recovery could not confirm its own record was written.

# D2's own required disclosure, the safe half: nothing was quarantined,
# recording works again.
project-board-audit-recovered-resumed = Audit: an interrupted recovery finished. Recording is working again.

# D2's own required disclosure, the condition its auto-recover-without-
# asking decision rests on (§3 of the risk document): not "your audit
# store was recovered" alone -- the path. `$path` is filesystem-derived
# and routed through `text_safety::quote_untrusted` before this key is
# ever reached, the same discipline every other filesystem-derived
# string on this surface already follows.
project-board-audit-recovered-quarantined = Audit: the previous audit file could not be read. It was moved to { $path } and a new one was started.

# RFC-047 PR-047-D, §3.2 rule 3: independent from the present-tense line
# above -- rendered whenever `AuditHealth::failure_count() > 0`, even
# once `status()` has returned to `Healthy`. "Capability returning is
# not the record healing": a session that had a real, unrecorded gap
# earlier keeps saying so for the rest of the session, the same
# "history, not a live gauge" shape `last_recovery` already uses.
#
# Response 365 required R1, §4.1 of the risk document: `$count` is
# `AuditHealth::failure_count()`, which counts *record write attempts*,
# not actions -- one user action (closing a project with several
# terminals, say) can make several best-effort writes, none of which
# short-circuits the others. Says "records", not "actions", because
# that is the quantity actually held: the third instance of this RFC
# naming a number for something adjacent to what was measured, and the
# first one fixed before shipping rather than found in review.
project-board-audit-history = { $count ->
    [one] Audit: {$count} record this session was not written.
   *[other] Audit: {$count} records this session were not written.
}

# RFC-045 PR-045-B, D1 and §6 of `what-a-configuration-file-must-not-do.md`:
# the user's configuration file exists and was **not** used -- compiled
# defaults are in force. Names the key responsible, which is the whole
# point: "your configuration was ignored" without saying which line
# broke it leaves a user re-reading a file whose error they cannot see.
# `$key` is file-derived (`section.field`, or a `<toml>`/`<file>`
# sentinel), already length-capped and control/bidi-escaped by the
# parser's own `bound_key_segment`, and routed through
# `text_safety::quote_untrusted` before reaching this key -- the same
# discipline `project-board-audit-recovered-quarantined` follows for a
# filesystem path.
# RFC-050 PR-050-C (D6′): shown on the one start whose recent-projects.json could
# not be read. The second line appears only when there were transcripts on disk at
# that start, and the third only when the file was moved aside.
# Response 394 (F1): the bytes are the figure read at boot, held in
# `RecentProjectsReset`, not the live one -- transcripts written later in the
# session are not "from before".
project-board-recent-projects-reset = The recent-projects list could not be read, so this start began with an empty one.
# RFC-051 D5: the other outcome, and deliberately a different sentence -- a user
# who sees the reset line must not have to guess whether their projects came
# back. Says what was damaged and what was done, without implying the user acted.
project-board-recent-projects-recovered = The recent-projects list could not be read, so it was restored from the last saved copy. Your projects and their settings are back.
project-board-recent-projects-reset-transcripts = Transcripts from before this start remain on disk: { $bytes } bytes in { $path }.
project-board-recent-projects-reset-moved = The unreadable list was moved to { $path }.
# RFC-049, response 385: policy removals are told to the user here. The audit
# record is not disclosure -- nobody reads the audit store -- and the cleanup
# marks and purges in one pass, so nothing is ever visibly `Expired` either.
# Absent when the last cleanup removed nothing.
project-board-transcript-policy-removal = { $count ->
    [one] Transcript retention removed { $count } transcript ({ $bytes } bytes) that was past the limits in your settings.
   *[other] Transcript retention removed { $count } transcripts ({ $bytes } bytes) that were past the limits in your settings.
}
# Deliberately separate from the line above: a deletion that failed has a
# remedy -- the file can be looked at -- and it goes on stopping the cleanup at
# every launch and project open until it is. "Nothing could be freed" would say
# none of that.
project-board-transcript-policy-deletion-failed = A transcript that retention tried to remove could not be deleted. It stays on disk, and the cleanup will stop at it again until it can be removed.
# RFC-056 D7: a run's record (`run.json`) that could not be read. The run is
# listed as a transcript with no run, never as a run with invented fields, and
# the record is renamed beside its transcript, never deleted.
project-board-run-record-set-aside = { $count ->
    [one] { $count } agent run record could not be read and was set aside under a .corrupt name beside its transcript. Its run is listed as a transcript with no run. Nothing was deleted.
   *[other] { $count } agent run records could not be read and were set aside under a .corrupt name beside their transcripts. Their runs are listed as transcripts with no run. Nothing was deleted.
}
# The record names a version this Tekstide does not know: written by a newer
# one. Renamed the same way, so a newer Tekstide can still read it.
project-board-run-record-set-aside-newer = { $count ->
    [one] { $count } agent run record was written by a newer Tekstide and was set aside under a .corrupt name beside its transcript, not guessed at. Its run is listed as a transcript with no run. Nothing was deleted.
   *[other] { $count } agent run records were written by a newer Tekstide and were set aside under a .corrupt name beside their transcripts, not guessed at. Their runs are listed as transcripts with no run. Nothing was deleted.
}
# Could not be read and could not be renamed either: still `run.json`, met
# again at the next open.
project-board-run-record-left-in-place = { $count ->
    [one] { $count } agent run record could not be read, and could not be renamed either. It stays where it was, and its run is listed as a transcript with no run.
   *[other] { $count } agent run records could not be read, and could not be renamed either. They stay where they were, and their runs are listed as transcripts with no run.
}
# RFC-076 D1, review 659's own required item: the scale still applies on
# screen either way -- this names only that the next launch will not start
# from it, so a reader who deliberately set the scale knows to try again
# rather than conclude they imagined pressing the chord.
project-board-interface-scale-save-failed = Interface scale: the last change could not be saved. It is still in effect now, but the next launch will start from the previous one. Try the chord again.
project-board-configuration-ignored = Configuration: ignored, defaults in force. The problem is at { $key }.
# The same problem found by a reload (`Ctrl+Alt+C`) and not at startup. A reload that fails leaves the
# settings that were in force before it untouched, so the startup line's "defaults in force" would be
# untrue here: they are the previous settings, which are the defaults only if nothing better was loaded.
project-board-configuration-reload-ignored = Configuration: the file was not reloaded. The settings from before stay in force. The problem is at { $key }.
# RFC-083 T4 (review 765): `theme.base` is "system" and the theme is dark because the system did not give
# one. A status, not a refused setting: it does not read as a fallback and has no reason selector.
project-board-configuration-system-not-said = Configuration: theme.base is "system", and the system has not said whether it prefers light or dark, so the dark theme is in force.
# RFC-083 T4 slice D (review 768): on macOS the setting is read when Tekstide starts and a change is not heard
# while it runs (review 766's measurement). The work order's words.
# RFC-058 D8/D9, corrected RFC-028 review 603: a second attempt to open a
# project another live Tekstide process already holds. Deliberately
# never says "switched to", "raised", "focused" or any synonym -- on
# Wayland this process cannot raise another window (winit's own
# `gain_focus` is documented unsupported there). The second sentence
# this used to carry ("It has been asked for your attention") claimed a
# knock that `project_lock::attention::request_attention` was never
# actually called to send from this code path -- true about nothing on
# either platform, not only on macOS, where the attention socket cannot
# yet bind at all. Removed rather than qualified: inventing an outcome
# to make the claim conditional would still say "could not ask" for the
# wrong reason (nobody tried), not the one a real, attempted-and-failed
# knock would describe. RFC-075 (reserved) owns wiring the knock itself
# and restoring a true second sentence once there is a real outcome to
# report.
project-board-open-blocked = This project is already open in another Tekstide window.

# §6's second state, and response 376's requirement that it name the
# key rather than count keys. Since PR-045-A the parser *refuses* every
# key it cannot deliver, so what survives to warn is only a key this
# build has never heard of -- a typo, or a key from a newer Tekstide.
# Either way the file loaded and that line does nothing, and this is
# the only place the user will ever be told. One line per key: a file
# with three typos is a file whose author mistyped three things.
project-board-configuration-unknown-key = Configuration: { $key } is not a setting this version knows, and has no effect.

# RFC-054 PR-054-A, D4: a setting whose configured value was **not used**, and
# why. The rest of the file applied and the default for this one stands. `$setting`
# is a name this build defines (escaped anyway); `$reason` is a closed set
# chosen by the parser, so a configured string is never echoed here; `$other`
# is another action's name, a fixed identifier, for the two reasons that name one.
#
# RFC-028 D9 Round 2, corrected review 650 round 3 (this comment said "three", naming only
# `not-a-string`/`chord-empty`/`chord-unknown-part`, and undercounted its own selector --
# `chord-no-ctrl-or-alt` and `chord-shift-digit` below belong to the same exception for the
# same reason and were never named here): the five reason arms quoted below that mention
# `Ctrl`, `Alt` or `Shift` are **deliberately not respelled** for macOS and must stay that
# way. They name `config.toml`'s own grammar -- the chord a user types into the file --
# which `Chord::parse` (crates/tekstide-core/src/navigation/chord.rs)
# accepts only `Ctrl`-spelled, on every host; it rejects `⌘`. Routing
# these through `Chord::display_spelling` would tell a macOS user to
# write `"⌘+Alt+J"` into `config.toml`, which the parser then refuses --
# the same defect the reverted `macos_mvp()` experiment proved real,
# reappearing here instead of in the policy table.
#
# **RFC-083 T2: one selector for the reason, and a small one for the head.** A theme color that fell
# back names the theme whose color stands (`$theme` is `dark`, `light` or `high-contrast`): "its
# default" would read as dark's under another base. Every other setting passes `none` and keeps
# "its default stands". Never the word the user wrote: `[theme-base-unknown]` names the three choices.
project-board-configuration-fallback = Configuration: { $setting } was not used, so { $theme ->
    [none] its default stands.
   *[named] the { $theme } theme's color stands.
} { $reason ->
    [not-a-string] It must be a chord in quotes, such as "Ctrl+Alt+J".
    [chord-empty] It is empty; write a chord such as "Ctrl+Alt+J".
    [chord-unknown-part] It has a part that is not Ctrl, Alt, Shift or a single letter or digit.
    [chord-repeated-modifier] It repeats a modifier.
    [chord-no-single-key] It needs exactly one key after the modifiers.
    [chord-key-not-rebindable] Only a letter A-Z, a digit 0-9, PageUp or PageDown can be the key.
    [chord-no-ctrl-or-alt] It needs Ctrl or Alt, or it would take that key away from typing.
    [chord-shift-digit] Shift with a digit is a different character on different keyboard layouts, so it would not reliably match.
    [not-rebindable-reserved] That action is reserved and cannot be rebound.
    [not-rebindable-dead] That action has no key at all, so there is nothing to rebind.
    [reserved-chord] That chord is reserved for { $other }.
    [collision] That chord already reaches { $other }.
    [not-a-string-colour] It must be a color in quotes, such as "#1E1E24".
    [not-a-string-family] It must be a font family name in quotes, such as "Inter".
    [colour-malformed] It is not a color; write # and six hex digits, such as "#1E1E24".
    [colour-alpha-not-allowed] Only the scrim can be transparent; write # and six hex digits.
    [low-contrast] Its contrast with { $other } is { $ratio_whole }.{ $ratio_tenths }{ $ratio_hundredths }:1, below the 4.5:1 that keeps text readable.
    [low-contrast-focus] Its contrast with { $other } is { $ratio_whole }.{ $ratio_tenths }{ $ratio_hundredths }:1, below the 3:1 that keeps the focus border visible.
    [low-contrast-scrollbar] Its contrast with { $other } is { $ratio_whole }.{ $ratio_tenths }{ $ratio_hundredths }:1, below the 3:1 that keeps a scrollbar's handle visible.
    [low-contrast-dialog-border] The dialog's border (theme.accent) against the window as the scrim dims it (theme.background with theme.scrim over it) is { $ratio_whole }.{ $ratio_tenths }{ $ratio_hundredths }:1, below the 3:1 that keeps the dialog's edge visible.
    [low-contrast-high-contrast] Its contrast with { $other } is { $ratio_whole }.{ $ratio_tenths }{ $ratio_hundredths }:1, below the 7:1 the high-contrast theme holds text to.
    [low-contrast-focus-high-contrast] Its contrast with { $other } is { $ratio_whole }.{ $ratio_tenths }{ $ratio_hundredths }:1, below the 4.5:1 the high-contrast theme holds the focus border to.
    [low-contrast-scrollbar-high-contrast] Its contrast with { $other } is { $ratio_whole }.{ $ratio_tenths }{ $ratio_hundredths }:1, below the 4.5:1 the high-contrast theme holds a scrollbar's handle to.
    [low-contrast-dialog-border-high-contrast] The dialog's border (theme.accent) against the window as the scrim dims it (theme.background with theme.scrim over it) is { $ratio_whole }.{ $ratio_tenths }{ $ratio_hundredths }:1, below the 4.5:1 the high-contrast theme holds the dialog's edge to.
    [theme-base-unknown] It must be "dark", "light", "high-contrast" or "system", in quotes; the default is "dark".
    [not-a-whole-number] It must be a whole number of lines, 0 or more, such as 5000.
    [not-a-boolean] It must be true or false, without quotes.
    [not-a-number] It must be a number, such as 14.
    [size-out-of-range] It must be between { $min } and { $max }.
    [family-empty] It is empty; write the name of an installed font family.
    [family-too-long] It is longer than { $max_family_chars } characters, so it is not a family name.
    [family-forbidden-character] A font is a family name, not a path: it cannot contain a slash, a backslash or a control character.
    [family-unavailable] No installed font family has that name.
   *[other] It could not be used.
}

# RFC-054 PR-054-C: a value that was **reduced to its limit** and is still in
# force -- so it does not say its default stands.
project-board-configuration-clamped = Configuration: { $setting } was reduced to { $reason ->
    [scrim-too-opaque] { $limit }% opaque, the most it can be: a dialog's backdrop must stay translucent, or it could pass for a window this application did not draw.
    [scrollback-above-cap] { $limit } lines, the most one terminal can keep within its memory budget.
   *[other] its limit.
}

# RFC-045 PR-045-C, D5: the `Ctrl+Alt+C` command RFC-023 §Hot Reload
# specified and never got. Named for what it does to the file, not for
# the dialog it may raise -- a reload that changes nothing sensitive
# raises none.
keyboard-help-reload-configuration = Re-read the configuration file

# RFC-045 PR-045-C, §5 -- **a security control, not a formatting
# preference.** `display_name` is user-controlled text a project can
# ship, so a profile calling itself "Claude Code" while pointing at
# /tmp/x is the exact spoof this confirmation exists to make visible.
# The body therefore names `$executable`, the path `resolve_executable`
# actually produced, and `$path`, the file the profile came from. Both
# are routed through `text_safety::quote_untrusted` before reaching this
# key. RFC-047 §5's wording constraints apply: state the fact, do not
# imply danger this profile does not carry, do not imply the user can
# fix anything from this dialog.
configured-profile-dialog-title = Launch a configured AI CLI?
configured-profile-dialog-body = Your configuration file asks to launch { $executable }. It was defined in { $path }. Nothing from that file has run yet this session.
configured-profile-dialog-launch = Launch it
# Review 771: a bare command is not at a path yet; it is looked for, on the reviewed system
# directories, when the launch happens. The earlier wording claimed more than anyone had checked. `$command` and `$searched` are both routed through `text_safety::quote_untrusted`.
configured-profile-dialog-executable-lookup = { $command }, looked for in { $searched }
# RFC-049 D4′, worded under RFC-047 §5: states the fact and why it happened,
# implies no danger, and offers no fix from here, because there is none to
# offer -- what could not be freed belongs to runs that may still be writing.
# Absent unless the cleanup at this launch's preflight left a budget over its
# limit, which is the only reason the line means anything when it appears.
configured-profile-dialog-transcript-budget-exhausted = This run's output will not be saved: the transcripts already on disk are at the limit, and nothing left could be removed without deleting a transcript that a run may still be writing.
configured-profile-dialog-cancel = Cancel

# RFC-045 PR-045-C, D4's reload half. Only *weakening* changes reach
# this dialog: RFC-023's asymmetry applies a tightening change directly,
# so a user who only tightened their settings is never asked anything.
# Says how many are waiting rather than naming them, because the audit
# record deliberately carries no field name either (D7/§4) and a dialog
# that named fields the record cannot would promise a traceability that
# does not exist.
configuration-reload-dialog-title = Apply weakened settings?
configuration-reload-dialog-body = { $count ->
    [one] Your configuration file changed {$count} security-relevant setting in a way that allows more than before.
   *[other] Your configuration file changed {$count} security-relevant settings in ways that allow more than before.
}
configuration-reload-dialog-apply = Apply them
configuration-reload-dialog-cancel = Leave them unapplied

# RFC-017 PR-017-E: response 150 Required -- `session_bar.rs`'s entries
# were hardcoded English (`slot_label`/`status_label`), the same shape
# `CountDisplay::label()`/`AttentionState::label()` are banned from this
# crate for. One key, two symbol selectors (`$slot`, `$status`) plus a
# genuine number (`$number`) -- the same one-message-one-lookup pattern
# `status-bar-summary`/`project-board-attention` already use, not a
# string built by concatenating three separately-resolved lookups.
session-bar-entry = Terminal { $number } ({ $slot ->
    [primary] Primary
    [secondary] Secondary
   *[hidden] Hidden
}) — { $status ->
    [starting] Starting
    [running] Running
    [exited] Exited
    [failed] Failed
    [terminating] Terminating
   *[unknown] Unknown
}

# RFC-040 PR-040-C, D2: "terminal launch on the workspace" -- always
# shown in Terminal Immersion, panes empty or not; `terminal-launch-refused`
# above already renders the honest reason when the limit is reached, so
# this button is never hidden, only sometimes followed by that notice.
terminal-workspace-launch-button = + New Terminal

# Terminal launch UX handoff: "refusal must be a typed error the shell
# can render... the user pressed a key and is owed a visible answer."
# One message, `$reason` a compile-time symbol
# (`TerminalLaunchRefusal`'s own shape, never the refusal's Rust
# `Debug` text), matching `session-bar-entry`'s own pattern rather than
# a hardcoded shell-local string.
terminal-launch-refused = { $reason ->
    [limit] { $limit ->
        [one] This project has reached its limit of 1 running terminal, AI CLI runs included. To open another, end it: type exit in its shell, or quit its AI CLI.
       *[other] This project has reached its limit of { $limit } running terminals, AI CLI runs included. To open another, end one: type exit in its shell, or quit its AI CLI.
    }
   *[error] Couldn't start a terminal.
}

# RFC-022 PR-022-D: same shape as `terminal-launch-refused` above.
# `not-found` is the common first-run state (no AI CLI installed where
# this profile looks) -- an honest, useful message, not a bug to route
# around (response 218). `workspace-blocked` is the correctly-refused
# case for an untrusted project (the profile may discover workspace
# files, so a Restricted project refuses until trust is granted).
# RFC-060 PR-060-D: `approval-socket-path-too-long` names what
# `bind()` already distinguishes internally -- what to change (a
# shorter `XDG_STATE_HOME`), never an arithmetic byte limit, since
# `sockaddr_un`'s real capacity differs by platform and the exact
# budget left for the state directory also depends on the agent run's
# own id and the `approval/` segment -- stating a number here would be
# wrong on another machine even when it was right on this one.
agent-run-launch-refused = { $reason ->
    [limit] { $limit ->
        [one] This project has reached its limit of 1 AI CLI run in progress. To start another, quit its AI CLI, or raise agent_run_limit in your configuration.
       *[other] This project has reached its limit of { $limit } AI CLI runs in progress. To start another, quit the AI CLI in one of them, or raise agent_run_limit in your configuration.
    }
    [not-found-in-directories] No usable AI CLI found. Tekstide looked for { $command } in { $searched } and found none it could run there. Install it in one of those places (and make sure it is executable), or set `default_profile` in your configuration to the one you have, and try again.
    [not-found-at-path] Couldn't run the AI CLI at { $command }: it is missing or is not an executable file. Check the path in your configuration, and try again.
    [workspace-blocked] This project isn't trusted yet — grant trust to start an agent run.
    [approval-socket-path-too-long] Couldn't start: your state directory's path is too long for the approval socket. Set XDG_STATE_HOME to a shorter path and try again.
   *[error] Couldn't start an agent run.
}
# The macOS version of `approval-socket-path-too-long` above, chosen by platform at compile time
# (`approval_socket_path_too_long_text`). On macOS the approval socket is under the per-user
# temporary folder, which `TMPDIR` decides; `XDG_STATE_HOME` changes nothing there, so the Linux
# advice cannot help.
agent-run-launch-refused-socket-path-macos = Couldn't start: the path of your temporary folder is too long for the approval socket. Start Tekstide with TMPDIR set to a shorter path, and try again.

# RFC-018 PR-018-B: same shape as `terminal-launch-refused` above --
# `$reason` a compile-time symbol (`TerminalPasteRefusal`'s own shape),
# never the refusal's Rust `Debug` text or the pasted content itself.
# `multiline` is structurally unreachable as of PR-018-C (a multi-line
# paste now opens the confirmation dialog instead of being refused) --
# kept only because `TerminalInputDecisionReason` is matched
# exhaustively; the text stays generic rather than naming a state that
# can no longer occur.
terminal-paste-refused = { $reason ->
    [multiline] Multi-line paste blocked.
    [control] Paste blocked: it contains control characters.
    [wrong-target] Paste blocked: the target terminal changed.
    [too-large] Paste blocked: larger than 256 KiB.
   *[trusted-ui] Paste blocked while a dialog is open.
}

# RFC-019 PR-019-B: the explorer tree is trusted chrome, so `$name` is
# untrusted text -- escaped via `text_safety::quote_untrusted` before it
# ever reaches `CatalogArgs::untrusted`, never the raw file name. `$kind`,
# `$state`, and `$symlink` are compile-time symbols from
# `ExplorerNodeKind`/`ExplorerNodeState`/`FileAccessSymlinkStatus` --
# never the enum's own `Debug` text or `tekstide-core`'s hardcoded-English
# label functions (`explorer_node_kind_label` and friends), which is
# exactly what this one message replaces. One lookup, four selectors,
# matching `session-bar-entry`'s own shape rather than concatenating
# separately-resolved strings.
#
# RFC-030 PR-030-C, REQ-GIT-003: `$git`, a fifth selector, from
# `FileGitStatus` by way of `explorer.rs`'s own `git_status_symbol` --
# `*[none]` covers "no project Git summary", "outside any repository",
# "a refused/branch-only repository", and "no entry for this exact path"
# alike, all the same absent-badge rendering. `[renamed]`'s own wording
# covers a real rename *and* a copy (porcelain v2's `R`/`C` collapse to
# one `FileGitStatus::Renamed` upstream in `runtime::git`) -- reviewed at
# review 413: the word must stay true for both, not just the more common
# case.
#
# RFC-055, review 432 Q1 (**reverses RFC-052 PR-052-B's ordering**): **the name
# comes first, right after the icon, and the words that qualify it follow.**
# RFC-052 put the words first so that only the *name* would be clipped in the
# narrow sidebar. RFC-055 made that the wrong trade: an ignored directory reads
# `(collapsed) [ignored] target`, and the name -- the one part of a row that
# identifies it -- was cut to `t`, which is indistinguishable from a file named
# `t`. A clipped *name* invents a file that does not exist; a clipped *word* is
# visibly damaged. So the name identifies the row and the words qualify it, the
# order `browse-node-entry` already uses (two orders for one kind of row would be
# drift). `[OTHER]` stays where the icon would be: it is the kind of a link or
# special entry, not a qualifier of its name.
#
# RFC-052 PR-052-C: **a file-type icon replaces the `[DIR]`/`[FILE]` words**
# (D4). That is only allowed because kind is *also* carried by two other
# channels -- where the row sits (folders first, under their parent, with a
# `[+]`/`[-]` marker) and the name itself -- so an icon that does not render
# (no emoji font) costs a glyph, not a fact. **Every status stays a word**,
# and none is an icon: `(collapsed)`, `(blocked)`, `(unreadable)`,
# `[symlink]`, the Git words, and `[open]`. **The icons are text symbols
# (`▣ ▢ ▫`), not emoji, and that was measured, not styled**: colour-emoji
# glyphs cost six times as much to lay out (18 ms against 3 ms for the same
# 28-row window, PR-052-C) because each one goes through font fallback, and
# they need a font that many machines lack. Real per-file-type icons need an
# icon font, which is an asset and a dependency decision (RFC-054's). `[OTHER]` keeps its word: a link
# or special entry has no other channel that says what it is. `[open]` marks
# every document in the open set (RFC-065 PR-065-B), not only the active one,
# so the keyboard highlight (`>`) and what is open are two separately
# readable things without colour. Which member is active is a third,
# narrower fact this tag does not carry -- the editor's own header names it.
explorer-node-entry = { $kind ->
    [directory] ▣
    [directory-open] ▢
    [other] [OTHER]
   *[file] ▫
} { $name }{ $state ->
    [collapsed] {" (collapsed)"}
    [blocked] {" (blocked)"}
    [unreadable] {" (unreadable)"}
   *[available] {""}
}{ $symlink ->
    [in-root] {" [symlink]"}
    [unresolved] {" [broken symlink]"}
    [escapes-root] {" [symlink escapes root]"}
   *[none] {""}
}{ $git ->
    [modified] {" [modified]"}
    [added] {" [added]"}
    [deleted] {" [deleted]"}
    [renamed] {" [renamed or copied]"}
    [untracked] {" [untracked]"}
    [unmerged] {" [conflict]"}
    [ignored] {" [ignored]"}
   *[none] {""}
}{ $open ->
    [yes] {" [open]"}
   *[no] {""}
}

# RFC-052 PR-052-B: the explorer is a tree, so there is no "go up" row.
# `explorer-empty` now labels an *expanded* empty folder too.
explorer-empty = This directory is empty.

# An expanded folder whose scan is still running on a worker thread, and one
# that could not be read. The second carries no path or error text: both are
# attacker-influenced, and "cannot be read" is the whole useful message.
explorer-row-loading = Loading…
explorer-row-cannot-read = This folder cannot be read.

# **Nothing is hidden silently** (RFC-052 D8): the per-level cap left entries
# out, and the row says how many. `$bound` is `at-least` when the scanner
# stopped counting at its own limit, so the row never states a number it did
# not finish. `$count` is numeric, so the plural is chosen, not guessed.
explorer-omitted-entries = { $bound ->
    [at-least] At least { $count ->
        [one] one more entry
       *[other] { $count } more entries
    } not shown.
   *[exact] { $count ->
        [one] One more entry
       *[other] { $count } more entries
    } not shown.
}

# The whole tree passed its row bound.
explorer-rows-not-shown = { $count ->
    [one] One more row
   *[other] { $count } more rows
} not shown. Collapse a folder to see them.

# RFC-055 D7 / RFC-052 D8: **nothing is hidden silently.** With
# `explorer.show_ignored` off the ignored *files* are not drawn, and this row
# says how many were left out (an ignored folder keeps its row, collapsed and
# marked -- review 433 Q2). Short on purpose (rows are unwrapped); the
# key is named in the book.
explorer-ignored-hidden = { $count ->
    [one] One ignored file hidden
   *[other] { $count } ignored files hidden
}

# RFC-055, review 431 ruling 4: the status bar's Git state reads only a
# repository at the project root. When the ignore words in the tree came from a
# repository that is *not* the project's own -- one above it, or a checkout
# inside it -- the sidebar says so, so the two surfaces cannot look like two
# answers to one question. No path: it is attacker-influenced. **Short on
# purpose**: rows are unwrapped and the sidebar is about 33 monospace columns, so
# the first draft of this sentence ("Ignore rules come from the Git repository
# above this project.") was cut off at "the Git r" in the live capture.
explorer-ignore-rule = { $placement ->
    [above] Ignore rules: parent Git repo
    [below] Ignore rules: nested Git repo
    [git] Ignore rules: project's Git
    [floor-declined] Ignore rules: built-in (home)
    [floor-gate] Ignore rules: built-in, no Git
    [floor-failed] Ignore rules: built-in, failed
   *[floor-none] Ignore rules: built-in list
}

# RFC-055 D8: git's answer is as old as the scan that asked. There is no file
# watcher until RFC-026, so a `.gitignore` edited after a folder was read is not
# reflected until that folder is read again -- said whenever git's answer is in
# use (the built-in list is static and has nothing to go stale). RFC-052 shipped
# folder staleness in the book but never on screen; this is the on-screen form
# for the ignore marks.
explorer-ignore-age = Marks are as old as the scan

# RFC-026 review 454: shown only when watching has stopped, never as a positive state.
# Trusted, fixed text with no arguments, so no untrusted value can reach it (C2 by
# construction). Consequence first, then the action; no cause, and no library wording (C3).
# Two lines, one key each, because a sidebar line is one string.
watch-stopped-sidebar = Folders are no longer updating.
watch-stopped-sidebar-action = Reopen the project to resume.

# The sidebar draws only the rows that fit; this says which ones.
explorer-rows-position = Rows { $first }–{ $last } of { $total }

# `$message` here is `ProjectExplorerStatus::Error`'s own message
# (`ExplorerScanError`'s `Display`), which embeds the target's relative
# path -- attacker-influenced, the same class the node names above are.
# Escaped via `text_safety::quote_untrusted` before it reaches
# `CatalogArgs::untrusted`, same as `$name`.
explorer-status-error = Explorer error: { $message }

# RFC-038 PR-038-G: the folder browser -- `browse-node-entry` is
# `explorer-node-entry`'s own shape, narrowed: no `$kind` selector
# (every row is a directory by construction, `DirectoryBrowseScan`
# never lists anything else) and no `$symlink` selector (`BrowseNode`
# carries no symlink-status field at all -- see its own doc comment for
# why browsing follows symlinks rather than tracking them). `$name` is
# untrusted, escaped via `text_safety::quote_untrusted` before it
# reaches `CatalogArgs::untrusted`, same discipline as the project
# explorer's own node names.
browse-node-entry = { $name }{ $state ->
    [collapsed] {" (collapsed)"}
    [unreadable] {" (unreadable)"}
   *[available] {""}
}

browse-parent-entry = [UP] ..

browse-empty = This directory has no subdirectories.

browse-truncated-notice = Listing truncated — not all entries are shown.

browse-dialog-title = Choose a project folder
# `$path` is `DirectoryBrowseScan::current_dir` -- a real, canonical
# filesystem path, untrusted exactly as a node name is (escaped by the
# caller, `surface::explorer::browse_tree_lines`, before this key ever
# sees it).
browse-dialog-current = Current: { $path }
browse-dialog-hint = Enter opens a folder; Space chooses the folder shown above; Escape cancels.
browse-navigate-error = Couldn't open { $path }.
# RFC-040 PR-040-B: the real, clickable equivalent of `Space` -- commits
# `browse-dialog-current`'s own folder, not whichever row is highlighted
# (that is what a row click does instead, `Enter`'s own mouse equivalent).
browse-dialog-choose-button = Open this folder

# RFC-019 PR-019-C: the editor's chrome header -- everything here is
# chrome (RFC-016's editor exception applies only to the text area
# itself), so `$path` is untrusted and escaped the same way an explorer
# node name is. `$state` replaces `text_document_state_label` (the fourth
# named hardcoded-English producer) -- a compile-time symbol from
# `TextDocumentState`, never the label function's own English word.
editor-chrome = { $path }{ $state ->
    [dirty] {" (unsaved changes)"}
    [external-changed] {" (changed on disk, not reloaded)"}
    [external-deleted] {" (deleted on disk, not reloaded)"}
    [conflict] {" (conflict)"}
    [save-error] {" (save error)"}
   *[clean] {""}
}

# RFC-006 Amendment 1 / RFC-019 PR-019-D: the cursor's own position,
# 1-indexed for display -- `TextCursor` itself is 0-indexed internally,
# matching every other zero-based offset in this crate. Trusted output
# only (two numbers); nothing here is attacker-influenced.
editor-cursor = Line {$line}, Column {$column}

# RFC-040 PR-040-C, D2: "save on the editor" -- shown whenever a
# document is open, regardless of dirty state, matching `Ctrl+S`'s own
# always-available behaviour (`attempt_save_active_document` is a safe
# no-op-shaped call on a clean document, not an error).
editor-save-button = Save

# RFC-065 PR-065-D, D6: saves every open document, not only the active one -- new work, not a
# loop around Save: a partial save-all can fail partway, and `editor-save-all-summary`/
# `editor-save-all-outcome-row` below say which landed. Shown whenever a document is open, the
# same always-available rule `editor-save-button` already uses.
editor-save-all-button = Save All

# The save-all summary line: how many of the open set were actually written. Always shown
# after a save-all runs, success included -- a save-all that only speaks up on failure would
# leave a user unable to tell "nothing happened yet" from "all of it worked."
editor-save-all-summary = Save all: { $succeeded } of { $total } saved

# One row per document save-all did **not** write, naming it and why -- `$path` is untrusted
# and escaped the same way `editor-chrome`'s own path is. `$reason` is a compile-time symbol
# (`SaveDecision`'s own non-`Saved` variants), never `TextDocumentSaveError`'s raw `Display`,
# which would embed the path a second time, unescaped.
editor-save-all-outcome-row = { $path } -- not saved: { $reason ->
    [external-change] changed on disk
    [root-escape] escapes the project root
    [unsafe-symlink] unsafe symlink
    [write-failed] write failed
   *[saved] { "" }
}

# RFC-027 D9, §1 row 4: named at the moment a dirty document's own unsaved text stops
# being protected -- a refusal swallowed silently would be the exact "claims protection it
# is not providing" row 4 forbids. `$path` is untrusted and escaped the same way
# `editor-save-all-outcome-row`'s own is; `$bytes`/`$limit` have no plural machinery,
# matching `trust-settings-retained-transcripts`'s own byte figures.
#
# Review 495: none of the three say "against a crash" -- after Amendment 1 a record protects
# unsaved work across an ordinary quit too, the common case, not only the rare one; scoping
# the wording to "a crash" understated what a refusal actually costs. Review 496: dropping the
# trigger must not also drop the object -- each line names what is missing (a recovery copy),
# not only that something, unnamed, failed.
editor-recovery-persist-refusal-too-large = { $path }: too large to keep a recovery copy ({ $bytes } bytes, over the { $limit }-byte limit)
editor-recovery-persist-refusal-total-bound = { $path }: no recovery copy kept -- would put retained recovery data over its own { $limit }-byte limit
editor-recovery-persist-refusal-io = { $path }: could not keep a recovery copy

# RFC-027 PR-027-C, Amendment 1: offered by the presence of recovery records, never by the
# crash marker -- `$project` is the project's own display name, untrusted and escaped the
# same way every other project-name rendering already is.
recovery-offer-title = Recover unsaved work in { $project }?
# D3: the offer itself has to say so, since nothing about the recovered buffer shows it.
recovery-offer-no-undo-notice = Recovered documents come back without their undo history.
# `$path` is untrusted, escaped the same way `external-change-dialog-body`'s own path is;
# `$outcome` is a small, fixed, program-chosen symbol, not raw error text (see
# `RecoveryOfferRefusalReason`'s own doc for why). D5's own two disk outcomes (unchanged,
# changed-or-gone) are `recovered`/`conflict`; the rest are this call's own refusals.
recovery-offer-row = { $path }{ $outcome ->
    [recovered]  — recovered
    [conflict]  — recovered (the file on disk has since changed)
    [already-open]  — not recovered: already open
    [at-limit]  — not recovered: too many documents are already open
    [other]  — not recovered
   *[pending] {""}
}
recovery-offer-done-button = Done
recovery-offer-hint = Tab/Shift+Tab moves focus; Enter recovers the highlighted document; Escape leaves the rest for next time.

# RFC-026, release 0.29.0: a user-driven reload, the same action
# `external-change-dialog-reload` offers from the save-blocked dialog, reachable
# directly from the editor's own chrome. Shown only when `editor::view`'s own
# guard says there is something real to reload: `ExternalChanged` or `Conflict`.
editor-reload-button = Reload

editor-empty = No file is open. Select a file in the explorer and press Enter.

# RFC-057 D3: the undo depth bound is stated when reached, not silently
# forgotten -- `$limit` is `UNDO_MAX_DEPTH`, a real number rather than a
# vague "a lot," so a user who hits it knows exactly what it means.
editor-history-bound-reached = Undo history limit reached ({ $limit } edits) -- the oldest edit can no longer be undone.

# `$message` is `TextDocumentOpenError`'s own `Display`, which -- like
# `ExplorerScanError`'s -- embeds the target's relative path in every
# variant, including the 4 MiB `TooLarge` refusal this message renders.
# Escaped before it reaches the catalog, the same finding PR-019-B made
# for `explorer-status-error` applied here before it needed catching in
# review a second time.
editor-open-error = Could not open file: { $message }

# RFC-019 PR-019-D: the conflict dialog `TextDocument::save()`'s
# unconditional `BlockedExternalChange` refusal renders into --
# `save()` has no force-overwrite bypass, so this dialog is the only way
# past a conflict. `$path` is the same attacker-influenced, escaped path
# `editor-chrome`'s header already shows. Reload re-opens the file fresh
# (discarding local edits, taking disk's current content); Dismiss/
# Escape leaves the file untouched -- mirrors `paste-confirm-dialog-*`'s
# shape exactly.
#
# RFC-019 PR-019-E: `ProjectContentStatus::Conflict` (this modal's own
# trigger) is set for two different real situations --
# `TextDocument::save()`'s own `block_external_change` sets the
# document's state to `Conflict` only when the buffer was actually
# dirty, and to `ExternalChanged` otherwise (nothing local to lose).
# `$reason` selects between them so this dialog never claims "your local
# changes will be discarded" when there were none -- found live during
# closeout (`content status: conflict | document: external changed |
# dirty files: 0`, a real save on a real clean-but-externally-changed
# document), not merely reasoned about.
external-change-dialog-title = File Changed On Disk
external-change-dialog-body = { $path } changed on disk since it was opened. { $reason ->
    [conflict] Reload to see the new content (your local changes will be discarded), or dismiss to keep editing without saving.
   *[external-changed] Reload to see the new content, or dismiss to keep your current view without saving.
}
external-change-dialog-reload = Reload
external-change-dialog-dismiss = Dismiss
external-change-dialog-hint = Tab/Shift+Tab moves focus; Enter activates; Escape always dismisses.

# RFC-022 PR-022-E: `$command` is `ApprovalRequest.display_command`,
# already escaped by the model (RFC-021's ten-probe suite) and
# isolation-wrapped here; `$cwd` is `ApprovalRequest.cwd`, raw from the
# adapter and escaped for the first time at this widget (response 221 --
# it is the sharper attack surface, since a user skims the directory to
# confirm context rather than reading it as carefully as the command).
# `$risk` is Tekstide's own classification, never adapter text, so it
# needs no escaping.
approval-dialog-title = Command Approval Requested
approval-dialog-body = An AI CLI is asking to run:
    { $command }
    in { $cwd }.
    Risk: { $risk ->
        [low] Low
        [medium] Medium
        [high] High
       *[destructive] Destructive
    }
# what-the-dialog-must-not-lie-about.md §2: "the highest-consequence
# sentence in this RFC." States plainly, in the words a user actually
# reads (not only in documentation), the three things this dialog must
# never let a user assume by omission: that a decision here is
# enforced, that approving means the command is safe, and that the
# command shown is all the adapter will do. Response 222: the third
# non-claim does not depend on open question 3 (RFC-022's interrupt-
# timing question, still open as of this text) -- it is about what a
# single dialog's authority covers, true whenever the dialog appears,
# regardless of how or when it was reached.
approval-dialog-cooperative-notice = This choice is advisory, not a safeguard: Tekstide sends it to the AI CLI, but the AI CLI decides whether to actually run the command. Approving does not make the command safe, and rejecting cannot stop the AI CLI from running it anyway. This is also only one request -- the AI CLI may make others, with or without asking.
approval-dialog-approve = Approve Once
approval-dialog-reject = Reject
# Review 774, U11: an approval whose record could not be written is not sent; the dialog says so and
# stays open (the rule mimlys's card follows, `mimlys-decision-not-recorded`).
approval-dialog-not-recorded = Tekstide could not write its record of your approval, so it sent nothing. The request is still waiting: you can reject it, or try again.
# Response 222: matches RFC-018's paste dialog ("Escape always cancels"),
# not `external-change-dialog-hint`'s "dismisses" -- and deliberately
# does not say what Escape leaves behind. The previous wording ("leaves
# this request pending") committed to a state open question 3 has not
# decided exists: if that question resolves toward interrupt-on-arrival,
# a request Escape leaves pending has to do *something* next (reappear,
# queue, expire) that is not yet designed. Provisional until 220 answers
# it -- do not extend this hint to describe outcomes this line does not
# yet know about.
approval-dialog-hint = Tab/Shift+Tab moves focus; Enter activates; Escape always cancels.

# RFC-022 PR-022-E ("the arrival model"), response 233: the queue-viewing
# surface (`ProjectOpenSurface::ApprovalHistory`). Renders every retained
# `ApprovalRequest` for the active project -- decided and expired
# included, not only ones still awaiting a decision, so the two notices
# below are non-optional, not cosmetic.
approval-history-heading = Approval History
# The retention-limit disclosure: this list shows the most recently
# retained requests, not the project's complete history -- deliberately
# unnumbered (no `$limit` interpolation) so the copy stays true whether
# or not `approval_history_limit` is configured, rather than branching
# on an `Option<u32>` the render layer would otherwise have to unwrap.
approval-history-retention-notice = This list shows the most recently retained requests. Older entries may already have been removed to stay within this project's retention limit -- this is not necessarily the complete history.
# The classifier-limitation disclosure (task-breakdown-pr-plan.md's own
# non-optional item): risk level is Tekstide's own inference from the
# command's argv, not a guarantee. An unclassified or misclassified
# command can still be destructive.
approval-history-classifier-notice = Risk level is Tekstide's own automatic classification of the command, not a guarantee -- an unrecognized or misclassified command can still be destructive. Read the command itself, not only its risk label.
approval-history-empty = No approval requests recorded for this project yet.
# `$command`/`$cwd`/`$risk` reuse `approval-dialog-body`'s own escaping
# and selector conventions exactly (untrusted, quoted before this point;
# risk is Tekstide's own classification, never adapter text). `$state`
# is this surface's own addition -- distinguishing "still Pending and
# answerable" from "still Pending but expired" is the entire reason
# response 231/RFC-022 requires this surface to exist at all ("visibly
# unanswerable, not merely fail when acted on").
approval-history-entry = { $command }
    in { $cwd }
    Risk: { $risk ->
        [low] Low
        [medium] Medium
        [high] High
       *[destructive] Destructive
    }
    Status: { $state ->
        [answerable] Awaiting your decision
        [expired] Expired -- no longer answerable
        [approved] Approved once
        [rejected] Rejected
        [edited-and-approved] Edited and approved
       *[unknown] Unknown
    }
approval-history-entry-open = Open

# RFC-040 PR-040-C, D2: `top_bar_actions_row`'s own two labels -- global
# actions, in the chrome on every route.
top-bar-trust-settings-button = Trust Settings
top-bar-help-button = ?
# RFC-059 D7: the third, also global and always shown -- the audit store
# is app-wide, the same no-active-project-required shape `Help` already
# has.
top-bar-audit-button = Audit
# RFC-076 PR-076-C, D4's own amendment: the fourth global, always-shown
# action -- "Text size" names what it does in words, not an icon, since
# this is the one control whose audience may not resolve a small glyph.
# Advances through the five steps (`Ctrl+Alt+1`-`5`'s own values),
# clamped at the largest -- response 660's own required correction:
# wrapping back to the smallest would make this button occasionally
# shrink the text it exists to grow, at the exact moment a reader
# pressed it because they could not read the screen. "Reset" is its own
# button beside it, so the one most useful jump (back to 100%) never
# costs more than one press regardless of which step this one is on.
top-bar-text-size-button = Text size: { $percent }%
top-bar-text-size-reset-button = Reset

# RFC-032: `ProjectOpenSurface::TrustSettings`'s own view. `$state` is a
# compile-time literal symbol (`trust_state_symbol`), never
# `WorkspaceTrust`'s own `Debug` text.
trust-settings-empty = No active project.
trust-settings-heading = Workspace Trust
trust-settings-current-state = Current state: { $state ->
    [trusted] Trusted
    [revoked] Revoked (not currently trusted)
   *[restricted] Restricted
}
trust-settings-grant-button = Grant Trust…
trust-settings-revoke-button = Revoke Trust

# RFC-081 work order, 742 round 2: shown under the control, for the project,
# when the latest change to it did not reach the recent-projects file. The
# revoke line is worded as it is because a revoke whose audit record AND file
# save both failed would be restored as Trusted by the next start.
trust-settings-grant-not-saved = Trust is granted for this session only. It could not be saved, so the next start will open this project Restricted.
# 742 round 4: the grant took effect but could not be RECORDED (no Applied row in
# the audit store), so the saved list does not say Trusted. Shown in place of the
# not-saved line, for every unrecorded grant.
trust-settings-grant-not-recorded = Trust is granted for this session only. It could not be recorded, so the next start will open this project Restricted.
trust-settings-revoke-not-saved = Trust is revoked, but the change could not be saved. If this project shows Trusted after the next start, revoke it again.

# RFC-033 PR-033-B: "for future runs" is load-bearing, not decoration --
# what-purge-must-remove.md requires declining future capture to never
# read as deleting transcripts that already exist. This setting is
# per-project and persists across a restart, independent of trust
# state.
trust-settings-capture-current-state = Transcript capture: { $state ->
    [declined] Off for future runs
   *[enabled] On
}
trust-settings-capture-decline-button = Decline Future Capture
trust-settings-capture-allow-button = Allow Future Capture
trust-settings-capture-decline-not-saved = Capture is declined for this session only. It could not be saved, so the next start will capture this project's runs again.
trust-settings-capture-allow-not-saved = Capture is allowed for this session only. It could not be saved, so the next start will decline capture for this project again.

# RFC-033 PR-033-C: `transcript_local_data_summary`'s own framing --
# "a user deciding whether to purge needs to see what is retained."
# `$bytes` has no plural machinery, matching `agent-run-detail-window-full`'s
# own precedent for a byte count elsewhere in this file; `$count`
# (transcripts) does, matching every other item-count key here (e.g.
# `project-board-dirty-file-count`).
trust-settings-retained-transcripts = Retained locally: { $count ->
    [one] {$count} transcript
   *[other] {$count} transcripts
} ({ $bytes } bytes), not counting their run records
# RFC-027 D10: a second, separate figure -- a recovery record is a different content
# type from a transcript, so it gets its own line rather than being folded into the
# count above (the §4.1 pattern: a number describing something adjacent to what it
# names). Purged by the same button, per D14 -- no second purge control exists for it.
trust-settings-retained-recovery-records = Unsaved-buffer recovery data retained locally: { $count ->
    [one] {$count} document
   *[other] {$count} documents
} ({ $bytes } bytes)
trust-settings-purge-button = Purge Project Transcripts…
# RFC-050 PR-050-C (D6′): bytes under this state directory's `transcripts/` that
# no purge will delete. After a recent-list reset this is every transcript the
# user has, so it states the fact only: it does not say the user did something,
# or that it is dangerous.
# Response 394 (F2): it says what `scan_transcript_disk_usage` measures. The
# figure is **one state directory**, not the computer, and `unclaimed_bytes` also
# counts entries this product did not write that sit inside a claimed project's
# directory -- so the line names both, rather than calling all of it orphaned.
trust-settings-unclaimed-transcripts = { $bytes } bytes in { $path } belong to no project in the recent list, or are files Tekstide does not recognise. Purge does not reach them; they stay there until they are deleted.

# RFC-047 PR-047-C, D4: rendered only while `AuditHealth::status()` is
# `Degraded` -- absent the rest of the time, per §2/§5 of the risk
# document. Sits above the launch button below, so it is visible while
# the control is still live, not after the click. States only that
# recording will not happen -- not that the run itself is unsafe (§5:
# a broken audit store does not make a run more dangerous, only
# unrecorded) and not that anything here can fix it.
trust-settings-launch-agent-run-degraded-notice = This run will not be recorded while the audit store is degraded.
# RFC-049 D4' (response 397): beside the launch button, where RFC-047 D4 already
# puts its own pre-click line. States what is true now -- a launch runs the
# cleanup first, so this can be relieved by the time the run starts -- rather
# than promising that the next run will go unsaved. Absent when no budget is
# over its limit.
trust-settings-launch-agent-run-transcript-budget-notice = Transcripts on this computer are at their retention limit. If nothing can be removed when you launch, the run will start without saving its output.

# RFC-040 PR-040-C, D2: "agent run where a trusted project's actions
# live" -- always shown, not hidden while Restricted: `Ctrl+Alt+A`
# already allows the attempt and shows the real refusal notice when
# untrusted, so the button reuses that same honest, already-tested
# behaviour rather than a second, silent-when-untrusted path.
trust-settings-launch-agent-run-button = Launch AI CLI Run
trust-settings-agent-run-report-button = AgentRun Report
trust-settings-approval-history-button = Approval History

# PR-020-B: `ProjectOpenSurface::AgentRunDetail`'s own view -- the most
# recently launched run in the active project (this slice's own answer
# to "which run is current"), rendering its transcript through
# `read_window`, escaped at the widget (`the-window-boundary.md` §2).
# The transcript body itself is not a Fluent message: it is rendered
# directly from `text_safety::quote_untrusted`'s escaped output
# (`agent_run_detail_transcript_body`), the same "raw content, not a
# translatable sentence" treatment the editor's own document body
# already gets -- only the chrome around it (this block's keys) goes
# through the catalog.
agent-run-detail-empty = No active project.
agent-run-detail-no-runs = No agent run in this project yet.
agent-run-detail-heading = AgentRun Report
agent-run-detail-no-transcript = No transcript is available for this run.
# RFC-050 D3 and RFC-049 D4′: when the run records *why* it was never given a
# transcript, the detail says that instead of the generic line above. Neither
# case is the user declining capture, and neither is a failed write.
agent-run-detail-no-transcript-writer-lock = This run has no transcript: its transcript file was already open and locked by another Tekstide when the run started, so nothing was written rather than writing over it.
agent-run-detail-no-transcript-budget-exhausted = This run has no transcript: the transcripts already on disk were at the limit when it started, and nothing left could be removed without deleting one a run may still be writing.
# RFC-056 D6/D12: a run restored from its record is a record, not a running
# thing, and these replace "finished"/"still active", which say something a
# restored run cannot know. `Unknown` is unknown: never the start, never zero,
# never the moment the record was read.
agent-run-detail-restored-ending-unknown = This run was restored from its record. Tekstide does not know when it ended: the app closed while it was running, or it was detached.
agent-run-detail-restored-ended = This run was restored from its record. Tekstide saw it end at { $ended }.
# RFC-056 PR-056-D: the classification, notes and export controls on the
# AgentRun Report. Every button carries the key that does the same thing.
agent-run-report-classification-heading = Your classification of this run (a label for you; nothing here is inferred from the run):
agent-run-report-class-coding = 1 Coding
agent-run-report-class-review = 2 Review
agent-run-report-class-documentation = 3 Documentation
agent-run-report-class-testing = 4 Testing
agent-run-report-class-refactoring = 5 Refactoring
agent-run-report-class-release = 6 Release
agent-run-report-class-custom = c Custom…
agent-run-report-class-clear = x Clear
agent-run-report-classification-none = Not classified yet.
agent-run-report-classification-custom = Custom classification: { $label }
agent-run-report-notes-heading = Your notes (only you write these; nothing the run printed is ever put here):
agent-run-report-notes-none = No notes yet.
agent-run-report-notes-edit-button = n Edit notes
agent-run-report-export-button = e Export report…
agent-run-report-field-custom = Custom classification, up to { $max } characters:
agent-run-report-field-notes = Notes, up to { $max } characters. Shift+Enter starts a new line:
agent-run-report-field-export = Save this report as a new file. Type its full path:
agent-run-report-field-save = Save
agent-run-report-field-cancel = Cancel
agent-run-report-field-hint = Enter saves. Escape cancels. { $primary }+V pastes.
# Said before the file is written (D5): what it contains, and that it is then
# outside the product's reach.
agent-run-report-export-contains = The file will contain this run's recorded details, your classification and notes, { $count ->
    [one] {$count} changed file path
   *[other] {$count} changed file paths
} and the last { $bytes } bytes of its transcript, quoted. Lines you wrote begin with "| "; lines that came from the run begin with "> ".
agent-run-report-export-outside = Once written, the file is outside Tekstide: Tekstide cannot change or remove it, and purging this run does not remove it. It is never overwritten if it already exists.
agent-run-report-notice-exported = Wrote { $bytes } bytes to { $path }. Tekstide cannot change or remove that file, and purging does not.
agent-run-report-notice-not-absolute = That is not a full path. Type the whole path, starting with /.
agent-run-report-notice-folder-missing = The folder for that file does not exist.
agent-run-report-notice-already-exists = A file is already there. A report never replaces an existing file; choose a new name.
agent-run-report-notice-inside-state = That is inside Tekstide's own data folder. Choose a folder of your own.
agent-run-report-notice-write-failed = The report could not be written there. Nothing was saved.
agent-run-report-notice-blank-label = A custom classification needs some text.
agent-run-report-notice-not-recorded = This run has no record folder, so this is kept only until Tekstide closes.
agent-run-report-notice-record-failed = This could not be saved to the run's record. Tekstide will try again.
agent-run-detail-read-error = The transcript for this run could not be read.
# D5: `Complete` vs `StillBeingWritten`, in the type -- rendered as two
# distinct messages, never flattened into one "status" string with a
# boolean behind it.
agent-run-detail-status-active = This run is still active. The transcript below may still be growing.
agent-run-detail-status-finished = This run has finished. The transcript below is complete.
# D2: the **reader window** notice -- this is a tail slice of a
# possibly-larger file, not the writer's own truncation (see
# `agent-run-detail-writer-truncated` below, a separate and independent
# fact). `$delivered_start` is the *delivered* offset
# (`the-window-boundary.md` §1's own required report), which can differ
# from what was requested when resynchronization moved past a token
# straddling the raw boundary.
agent-run-detail-window-full = Showing the complete transcript ({ $total_len } bytes).
agent-run-detail-window-partial = Showing the most recent { $shown_len } bytes of a { $total_len } byte transcript, starting at byte { $delivered_start }.
# The **writer truncation** notice -- independent of the reader-window
# notice above. This means RFC-011's bounded writer itself stopped
# capturing before this run's real output ended; some of what the run
# actually produced was never saved anywhere, which no reader window
# size could recover.
agent-run-detail-writer-truncated = This transcript's own storage was truncated while it was being captured -- some of what this run produced was never saved, independent of the window shown above.

# RFC-020, the change review surface (`change-review-surface.md`): renders
# `ChangeSet::bounded_summary`, the most recent change set for the active
# project. Read-only -- RFC-034's own job is acting on one.
change-review-empty = No active project.
# RFC-053 D4: an empty state says what it is empty *of*. This surface
# holds agent-generated change sets, not the project's Git changes, which
# the status bar and the explorer's badges already show.
# Review 752, item 3: it also says *since when*. Change sets live only in the project's session
# (`session.rs`), which starts empty at every open, so after a project is reopened a run's changes
# are not here. "yet" claimed that none had ever been made; "since this project was opened" is
# what is true.
change-review-no-changes-yet = No AI CLI run has produced changes since this project was opened. This list is not kept when the project closes. Changes you made yourself are shown by the status bar and the file explorer.
change-review-heading = Change Review
# The RFC's own required, non-optional disclosure -- stated on the
# surface itself, not only in documentation, every time this surface
# renders, not only when something was actually excluded.
#
# RFC-035 PR-035-A closeout: corrected from "excludes .git/, target/,
# and node_modules/" -- that was true when RFC-020 shipped and stopped
# being true the moment .git/hooks/ and .git/config became watched.
# This is the exact "shipped statement this slice falsifies" the
# handoff's own closeout section names.
change-review-disclosure = Detected changes only, not all changes: detection is metadata-only and conservative, and excludes target/ and node_modules/ by design. Most of .git/ is excluded too -- only .git/hooks/ and .git/config are watched, since those are the two places a change could install or redirect code that runs on your machine. This is not a review, an approval, or a claim that a change is safe.
# `$status` is a compile-time literal symbol (`change_detection_status_symbol`),
# never `ChangeDetectionStatus`'s own `Debug` text. A truncated *scan*
# (`partial`) is a distinct fact from a *display* limit
# (`change-review-omitted-files` below) -- this line is never allowed to
# collapse into "nothing changed" the way `what-a-clickable-modal-must-not-become.md`'s
# own sibling documents already require elsewhere in this crate for a
# different kind of truncation.
change-review-detection-status = Detection: { $status ->
    [unavailable] Unavailable -- change detection could not run for this project
    [unsupported] Unsupported -- this project's detection source does not support this operation
    [partial] Partial -- the scan itself was bounded at { $limit } entries; more changes may exist and were never counted
    [failed] Failed -- { $reason }
   *[complete] Complete
}
change-review-detection-failure-cross-project-baseline = the baseline snapshot belonged to a different project
change-review-detection-failure-metadata-read-failed = a file's metadata could not be read
change-review-detection-failure-path-outside-root = a detected path resolved outside the project root
change-review-detection-failure-root-unavailable = the project root was not available to scan
# `$count` is `ChangeSetSummary::changed_file_count` -- the real total,
# independent of how many of `shown_changed_files` this surface actually
# lists below.
change-review-file-count = { $count ->
    [one] { $count } file changed
   *[other] { $count } files changed
}
# `$path` is untrusted -- filesystem-derived, attacker-influenceable,
# escaped through `text_safety::quote_untrusted` before it ever reaches
# this key, the same discipline every other rendered path in this crate
# already uses.
change-review-file-entry = { $path }
# The **display** limit, distinct from `change-review-detection-status`'s
# own `partial` branch above (the **scan** limit) -- `$count` is
# `ChangeSetSummary::omitted_changed_file_count`, always zero or more
# real files that were detected but are not individually listed above.
change-review-omitted-files = { $count ->
    [one] 1 more changed file is not shown above
   *[other] { $count } more changed files are not shown above
}
# RFC-035 PR-035-B, corrected per review response 326: a *third*
# truncation fact -- `$count` is `ChangeSetSummary::changed_files_omitted_by_detection`,
# paths a scan found but never stored at all because the true count
# exceeded `max_changed_paths`. Distinct from `change-review-omitted-files`
# above: that one is recoverable (the paths exist in the model, just past
# a display limit); this one is not (the paths are nowhere), and the
# wording says so rather than reading the same as the recoverable case.
change-review-detection-omitted-files = { $count ->
    [one] 1 further changed file was never recorded at all -- the scan capped how many it would track, and this one cannot be recovered by showing more
   *[other] { $count } further changed files were never recorded at all -- the scan capped how many it would track, and these cannot be recovered by showing more
}
change-review-review-state = Review state: { $state ->
    [accepted] Accepted
    [partially-accepted] Partially accepted
    [rejected] Rejected
    [superseded] Superseded
   *[unreviewed] Unreviewed
}
change-review-open-button = Change Review

# RFC-034: a review decision. `what-a-review-decision-must-not-claim.md` §4's own
# answer to the disclosure-density question -- one combined sentence rather than
# three separate ones, since finality (§3), session-scope (D0), and "no file is
# touched" (§1's falsifiable claim) are, from the reader's own perspective, one
# fact: *this is a note to yourself, for now.* Rendered once, beside the two
# buttons, only while they are offered (D4) -- never after a decision, when there
# is nothing left to disclose about a click that already happened.
change-review-decision-notice = Marking this here only records your own note about it: it changes no file, cannot be undone, and disappears when you close Tekstide.
# D3: a *different* fact from `change-review-content-stale`'s own wording, on
# purpose -- that one is about content read at a passed moment; this one is
# about a decision that is still about what was detected, not what is on disk
# now. Reuses `diff_content_is_stale`'s own check (RFC-024), not a second
# staleness notion. Rendered beside the decision controls, which stay live.
change-review-decision-stale-tree = The files on disk have changed since this change set was detected. You can still record your decision about what was detected.
# D1: exactly these two, from `Unreviewed`/`PartiallyAccepted` only, offering an
# opinion, never `PartiallyAccepted` or `Superseded` -- facts a button press is
# not the source of truth for. "Mark", not "Accept"/"Reject" alone: the label
# itself reads as recording a note, not performing an action, the same "the
# words must carry it, at the point of the click" requirement
# `change-review-decision-notice` above also exists to satisfy, redundantly by
# design.
change-review-accept-button = Mark accepted
change-review-reject-button = Mark rejected

# RFC-041, the change content preview (`what-a-content-preview-must-not-claim.md`).
# `$path` is untrusted -- filesystem-derived, escaped through
# `text_safety::quote_untrusted` before it ever reaches this key, the
# same discipline `change-review-file-entry` already uses.
change-review-content-heading = Preview: { $path }
# §1's own required, non-optional claim -- rendered on the screen,
# beside the content, every time a modified file's *current* content is
# shown. Never true for Added (the whole file is the whole change) or
# for anything else that reaches this surface.
change-review-content-not-a-diff = This is the file's current content, not a diff. It cannot show what changed -- only what the file looks like now. Whether the agent's own edit is still there, was reverted, or was overwritten by something else since, this screen cannot tell you.
change-review-content-deleted = This path was deleted. It was a { $kind ->
    [directory] directory
    [symlink] symlink
    [other] filesystem entry
   *[file] file
} before it was removed -- there is no content to preview.
change-review-content-non-text = This file is not text ({ $len ->
    [one] 1 byte
   *[other] { $len } bytes
}) -- no preview is attempted.
change-review-content-non-file = This path exists but is not a file (it is a { $kind ->
    [directory] directory
    [symlink] symlink
   *[other] filesystem entry
}) -- there is no content to preview.
# D2: refuse rather than render-with-a-warning. "Say which" -- this
# names the reason rather than a generic "cannot show content".
change-review-content-stale = This change set's baseline is no longer authoritative: the file has changed on disk since this preview was opened. Re-select it to see the current content, labelled honestly against what is on disk now.
# RFC-041 D1's own ablation case: retention was dropped (or never
# survived the application closing -- the same in-memory-only
# limitation `agent_run_change_baselines` already discloses). The
# metadata above is unaffected; only content preview is unavailable.
change-review-content-unavailable = Content preview is no longer available for this change set.
change-review-content-error-not-detected = This path is not part of the detected change set.
change-review-content-error-access = This file could not be opened for preview ({ $reason ->
    [absolute-path-not-allowed] an absolute path is not allowed here
    [invalid-relative-path] the path is not valid for this project
    [missing-path] the file no longer exists at this path
    [permission-denied] permission was denied
    [cannot-read-path] the path could not be read
    [root-escape] the path resolves outside the project root
   *[symlink-escape] a symlink in the path resolves outside the project root
}).
change-review-content-error-metadata-unavailable = This file's metadata could not be read.
change-review-content-error-too-large = This file is too large to preview: { $len } bytes exceeds the { $max } byte limit. Refused whole, not shown truncated.
change-review-content-error-read-failed = Reading this file's content failed.
# RFC-042 D3: a distinct refusal from the byte bound above -- a row
# count, not a byte count. Refused whole, never truncated, and never
# worded as a count of omitted *files* (this surface already has two of
# those, for a different thing).
change-review-content-error-too-many-lines = This file has too many lines to preview: { $lines } exceeds the { $max } line limit. Refused whole, not shown truncated.

# RFC-032 `what-the-trust-dialog-must-say.md`: `$path` is the project's
# **canonical** path -- what trust actually binds to
# (`docs/src/contributors/security-decisions.md`) -- escaped via
# `text_safety::quote_untrusted` before it ever reaches
# `CatalogArgs::untrusted`, the same primitive every other untrusted-text
# site in this crate uses. The canonical sentence (§3) is reproduced
# verbatim from the decisions page, not paraphrased; the present-and-
# future consequence (§4) and what revoking does and does not undo (§6)
# are both stated explicitly rather than left to be inferred by
# omission. The nine restricted-mode features are deliberately not
# listed anywhere in this message (§3): nobody weighs a nine-item list
# at a decision point.
trust-grant-dialog-title = Grant Workspace Trust?
trust-grant-dialog-body = { $path }

    Files inside the trusted folder may configure Tekstide and cause programs to run.

    This covers files written to this folder in the future too -- including anything an AI agent run here writes -- for this session and every session after, until you revoke it.

    Revoking stops it from loading again; it does not undo anything that has already run.
# Appended to `trust-grant-dialog-body` only when the project's root
# path (as opened) differs from its canonical path -- `$root_path` is
# escaped the same way `$path` above is.
trust-grant-dialog-symlink-notice = You opened this project at { $root_path }, which resolves to the folder above.
# RFC-047 PR-047-C, D4: appended to `trust-grant-dialog-body` only
# while `AuditHealth::status()` is `Degraded` -- absent the rest of
# the time, per §2/§5 of the risk document. Still part of the body
# shown above the still-live Grant button, so it is read before the
# click, not after. States only that recording will not happen -- not
# that granting trust is unsafe (§5: a broken audit store does not
# make trust more dangerous, only unrecorded) and not that anything
# here can fix it.
trust-grant-dialog-degraded-notice = The audit store has not been recording. If this grant cannot be recorded, it lasts for this session only.
trust-grant-dialog-grant = Grant Trust
trust-grant-dialog-cancel = Cancel
trust-grant-dialog-hint = Tab/Shift+Tab moves focus; Enter activates; Escape always cancels.

# RFC-033 PR-033-C, `what-purge-must-remove.md`: the confirmation must
# name the scope (this project only) and state the count/bytes affected
# -- `$count`/`$bytes` are captured at dialog-open time
# (`TranscriptPurgeModal`'s own doc), the same "captured, not re-read"
# shape `trust-grant-dialog-body` above already uses. Does not claim
# purge removes every trace: a tombstone remains
# (`purge_project_transcripts`'s own real behavior), so this message
# says only what disappears -- the bytes -- not "all data" or similar.
# RFC-056 D2, review 438: what purge removes is a run's stored data -- its
# transcript **and its record** -- so that is what this names. The number is the
# bytes of both; Trust Settings' own line says it counts transcripts only.
transcript-purge-dialog-title = Purge all runs' transcripts and records for this project?
transcript-purge-dialog-body = This permanently deletes { $count ->
    [one] {$count} run's transcript and run record
   *[other] {$count} runs' transcripts and run records
} ({ $bytes } bytes) stored locally for this project. Other projects are not affected. This cannot be undone.
# RFC-050 D3: found files still being written when the project opened. Absent when none.
transcript-purge-dialog-still-being-written = { $count ->
    [one] { $count } transcript was
   *[other] { $count } transcripts were
} still being written when this project opened, and will not be removed.
# RFC-050 D3′: a transcript purge deletes whose run may still be in progress.
# Absent when none.
# Response 394 (F3): "may", not "does". The count uses the deletion predicate,
# which is deliberately conservative -- `ReviewReady` and `Detached` count as
# live -- so a run this names can already have finished. The line says what is
# known: purge deletes the transcript either way, and does not stop a run.
transcript-purge-dialog-running-run = { $count ->
    [one] { $count } of these may belong
   *[other] { $count } of these may belong
} to a run that is still in progress. Its transcript is deleted either way, and deleting it does not stop the run.
transcript-purge-dialog-purge = Purge
transcript-purge-dialog-cancel = Cancel
transcript-purge-dialog-hint = Tab/Shift+Tab moves focus; Enter activates; Escape always cancels.

# RFC-039 PR-039-C, `what-closing-a-project-must-not-lose.md` §2: names
# the project by its canonical path, not display name alone -- the same
# minimal "{ $path }" shape `trust-grant-dialog-body` above already uses,
# since closing shares that dialog's own reason for needing the real
# path: a wrong belief here becomes a destructive action against the
# wrong target, unlike switching.
project-close-dialog-title = Close this project?
project-close-dialog-body = { $path }
# §1: prefixes what the close ends, listed by the `project-close-dialog-ends-*` lines below and
# joined with ", " (for example "This will end: 2 terminals").
project-close-dialog-live-work-prefix = This will end:
# RFC-081 slice E round 3 (review 748, round 2): what the close ends, by what it is, after the prefix
# above and joined with ", ". The same count `assess_close` calls running processes: every active
# terminal, and agent runs with no terminal of their own. Why the close asks is said in the quit
# question's own lines (`quit-dialog-busy-terminals`, `quit-dialog-agent-runs`).
project-close-dialog-ends-terminals = { $count ->
    [one] 1 terminal
   *[other] { $count } terminals
}
project-close-dialog-ends-agent-runs = { $count ->
    [one] 1 agent run
   *[other] { $count } agent runs
}
# RFC-066 D3, review 503's required fix: the blocked-up-front counterpart to the prefix
# above. These reasons are why the close cannot happen, not a consequence of it proceeding
# -- reusing "This will end:" here asserted the opposite of `project-close-dialog-blocked-
# title` two lines above it.
project-close-dialog-blocked-live-work-prefix = Blocked by:
# RFC-043 D1 + RFC-034 D4's rule: said before the click, while the
# controls are still live, not only after as a changed status line --
# see `project_close_dialog_names_running_processes`'s own doc for when
# this line shows at all.
project-close-dialog-running-process-detail = Backgrounded jobs end too, including jobs run with nohup or disown.
project-close-dialog-close = Close
project-close-dialog-cancel = Cancel
project-close-dialog-hint = Tab/Shift+Tab moves focus; Enter activates; Escape always cancels.
# RFC-066 D3: shown instead of `project-close-dialog-title` when the close is already
# blocked for a reason other than a running process -- not a question with a withheld
# "yes," since this dialog never offers one.
project-close-dialog-blocked-title = This project can't be closed yet
# RFC-066 D3: the sole control on a blocked-up-front dialog -- "Cancel" would imply a
# close was on offer to decline; nothing was.
project-close-dialog-dismiss = Dismiss
# RFC-066 D3: there is exactly one control here, so neither Tab/Shift+Tab nor "activates"
# describes anything real -- unlike `project-close-dialog-hint` above, which still does for
# the two-button dialog it belongs to.
project-close-dialog-blocked-hint = Escape dismisses.


# 0.12.1: descriptions for `keyboard_help::keyboard_help_lines`, one per
# live `KeybindingPolicy` rule. Before this release the string `Ctrl`
# appeared zero times in this catalogue while nine bindings were live, so
# every capability the product had was reachable only by reading
# `navigation.rs`. Each key is looked up from an exhaustive match in
# `keyboard_help.rs`, so a new user-visible action cannot compile without
# one; a *missing* key is caught by
# `every_live_binding_is_described_to_the_user`, since `Catalog::get`
# falls back to echoing the key rather than failing.
#
# Each description says what the action does AND what it needs, because
# the commonest way to conclude this product is broken is to press a key
# whose precondition is not met and watch nothing happen.
keyboard-help-open-project-board = Project Board
keyboard-help-open-project-entry-field = Add a project by path
keyboard-help-toggle-project-mode = Switch between Content and Terminal (needs an open project)
keyboard-help-launch-terminal = New terminal (needs an open project)
keyboard-help-paste-into-terminal = Paste into the focused terminal
keyboard-help-save-active-document = Save the active document
keyboard-help-undo-active-document = Undo the last edit (needs an active document)
keyboard-help-redo-active-document = Redo the last undone edit (needs an active document)
keyboard-help-launch-agent-run = Launch an AI CLI run (needs a trusted project)
keyboard-help-open-current-agent-run-detail = AgentRun Report for the latest run
keyboard-help-open-approval-history = Approval History (needs an open project)
keyboard-help-open-trust-settings = Trust Settings: grant trust, transcript capture and purge
keyboard-help-open-diff-review = Change Review: what the most recent agent run changed
keyboard-help-open-help = This list
keyboard-help-open-folder-browser = Browse for a project folder
keyboard-help-switch-active-project = Switch to the next open project
keyboard-help-switch-active-document = Switch to the next open document
keyboard-help-save-all-documents = Save every open document
keyboard-help-open-audit-view = Audit View: every recorded event, filterable and paged
keyboard-help-set-interface-scale-to-step-1 = Interface scale: smallest
keyboard-help-set-interface-scale-to-step-2 = Interface scale: step 2
keyboard-help-set-interface-scale-to-step-3 = Interface scale: step 3
keyboard-help-set-interface-scale-to-step-4 = Interface scale: step 4
keyboard-help-set-interface-scale-to-step-5 = Interface scale: largest
keyboard-help-reset-interface-scale = Interface scale: reset to 100%

# RFC-044 D2/PR-044-C: the surface-grouped section, generated from
# `SURFACE_ACTION_ORDER`/`surface_action_entry` in `keyboard_help.rs`, not
# hand-written -- a missing key here is caught the same way the global list
# above already is (`Catalog::get` falls back to echoing the key). Group
# headings first, then each surface's own descriptions, in the same order
# `SURFACE_ACTION_ORDER` declares.
keyboard-help-surface-tab-strip = Tab strip
keyboard-help-surface-explorer = Explorer
keyboard-help-surface-approval-history = Approval History
keyboard-help-surface-change-review = Change Review
keyboard-help-surface-trust-settings = Trust Settings
keyboard-help-surface-project-board = Project Board
keyboard-help-surface-project-board-path-field = Project Board: path field

keyboard-help-surface-tab-strip-close-project = Close the highlighted project's tab
keyboard-help-surface-tab-strip-go-to-project-board = With "Projects" highlighted, go to the Project Board
keyboard-help-surface-tab-strip-switch-to-project = With a project's own tab highlighted, switch to it
keyboard-help-surface-explorer-activate-row = Open the highlighted file, or open or close the highlighted folder
keyboard-help-surface-approval-history-open-entry = Open the highlighted approval history entry
keyboard-help-surface-change-review-mark-accepted = Mark the highlighted change accepted
keyboard-help-surface-change-review-mark-rejected = Mark the highlighted change rejected
keyboard-help-surface-change-review-select-file = Open the highlighted changed file
keyboard-help-surface-trust-settings-activate-trust-control = Grant or revoke trust, whichever is currently shown
keyboard-help-surface-trust-settings-toggle-transcript-capture = Toggle declining transcript capture
keyboard-help-surface-trust-settings-open-transcript-purge = Open the transcript purge dialog
keyboard-help-surface-project-board-reopen-project = Reopen the highlighted recent project
keyboard-help-surface-project-board-path-field-submit = Open the typed or pasted project path
keyboard-help-surface-project-board-path-field-dismiss = Dismiss the path field

# RFC-038 PR-038-C: the Help modal itself. Reachable from anywhere;
# replaces the Project Board's own former keyboard list.
help-dialog-title = Keyboard reference
help-dialog-hint = Escape closes this.
# RFC-040 PR-040-B: this modal's own real, clickable close control --
# no decision to make, just a mouse-reachable way out (this dialog had
# zero buttons of any kind until this slice).
help-dialog-close = Close

# 0.12.1: rendered beside `status-bar-summary`, on the same line so the
# status bar's height -- which `content_area_height` subtracts to size
# real terminal panes -- is unchanged. Points at the Project Board
# because that is where the full keyboard list lives when nothing is
# open; it is deliberately not a claim that Ctrl+Alt+P opens "help".
status-bar-key-hint = { $primary }+{ $alt }+P Project Board

# RFC-025 PR-025-B, REQ-NOTIFY-002: the active project's own status-bar
# fields, on the same line as `status-bar-summary` for the height reason
# `status-bar-key-hint`'s own comment states. Absent entirely when there is
# no active project (the Project Board route shows the migrated board
# notifications instead, not this).
#
# Trust state and Git state are unconditional once a project is active -- a
# project always has some trust state, and "not available" is Git state's own
# honest answer today (D5), not an absence. `$state` is a compile-time symbol
# (`trust_symbol`), the same select-on-a-literal-variant shape
# `project-board-branch-status` already uses.
status-bar-trust-state = { $state ->
    [trusted] Trusted
    [restricted] Restricted
    [revoked] Revoked
   *[unknown] Unknown
}
# RFC-030 PR-030-B: `Unavailable` (not a repository, or `git` itself
# missing/too old), `NotImplemented` (should not render in production once
# PR-030-B's trigger runs, but is the pre-first-evaluation default the type
# still allows) and `Unknown` (a read is in flight, or has not started yet)
# all share this one honest answer -- none of them says the *repository* is
# broken, only that this gate does not have a fact to show yet.
status-bar-git-not-available = Git: not available
# The gate accepted this repository's configuration (or, R1/R4-style, could
# only vouch for the branch) and a real branch name was read from `.git/HEAD`
# directly (D1' item 8) -- untrusted text (`$branch` is a branch name inside
# the repository being read, not something this application chose).
status-bar-git-branch = Git: { $branch }
# A real repository, `HEAD` read successfully, but detached -- no branch
# name exists to show, which is different from "not available" (the
# repository and its current commit are both known).
status-bar-git-detached = Git: detached

# REQ-NOTIFY-003: actionable labels, never a bare number, read straight from
# `ProjectRuntimeSummary` and absent at zero so the bar stays readable.
status-bar-running-sessions = { $count } running
status-bar-failed-sessions = { $count } failed
status-bar-pending-approvals = { $count } awaiting approval
status-bar-mimlys-waiting = { $count ->
    [one] 1 mimlys task waiting
   *[other] { $count } mimlys tasks waiting
}
# The containment watch's product decision (release-checklist.md, 2026-11-18):
# shown after a project close could not confirm one of its terminal sessions
# was actually empty afterward -- the one surface for the promise
# project-close-dialog-running-process-detail makes before the click. Says
# only what is known: never "a process is still running" (the enumeration
# failing to confirm is not an observation of a survivor), and no pids or
# command names (process-table text is untrusted input).
status-bar-containment-not-confirmed = A closed project's terminal session could not be confirmed empty afterward.
# RFC-030 PR-030-B, REQ-GIT-002: only present once the gate is `Accepted`
# (never for `AcceptedBranchOnly`/`Refused` -- those never reach
# `read_status_summary`, so these three fields are always `None` there) and,
# same "absent at zero" convention as the session labels above, only shown
# when actually non-zero.
status-bar-git-changed-files = { $count } changed
status-bar-git-ahead = { $count } ahead
status-bar-git-behind = { $count } behind

# RFC-059 D7: the audit view, a top-level destination reached from the
# Project Board's own "Audit" button (`top-bar-audit-button`), not nested
# inside Trust Settings -- the audit store is app-wide, so this surface
# shows every project's recorded events, not only the active project's.
audit-view-heading = Audit
# RFC-059 D2, review 530 Required 1: the required disclosure that says
# which question this surface answers -- "what happened", never "what is
# happening now" (that is Approval History's own question, and the two
# will legitimately disagree). Rendered unconditionally, every time this
# surface renders, by `audit_view::lines`.
audit-view-disclosure = What happened, as Tekstide recorded it -- kept until purged. This is not a live status: for what is pending right now, see Approval History.
audit-view-empty = No events match the current filters.
audit-view-clear-filters-button = Clear filters
audit-view-view-chain-button = View full operation chain
audit-view-load-more-button = Load more
# RFC-059 PR-059-C, §4/D5: the two purge controls. Project-scoped purge is
# reachable only once the project filter has picked a project -- the
# project button's own label never needs to say which, since the dialog
# it opens does (`audit-view-purge-dialog-title-project`).
audit-view-purge-global-button = Purge All Records…
audit-view-purge-project-button = Purge This Project's Records…
# §4: `AuditPurgeReceipt::deleted_record_count`, from the real `DELETE` --
# never a count taken before it, never the number of rows the page
# happened to have listed. Shown until the next action on this view.
audit-view-purge-receipt = Purge complete: { $count ->
    [0] no records were deleted
    [one] { $count } record was deleted
   *[other] { $count } records were deleted
}
# §6's other half, for a *write* this time rather than a read: the audit
# store can be open and otherwise healthy and still fail to complete a
# purge transaction. Must read as a failure, never a silent success.
audit-view-purge-failed = The purge did not complete: { $reason ->
    [path] the audit directory could not be reached
    [io] a disk write failed
    [busy] the store was busy
    [read_only] the store is read-only
    [storage_full] storage is full
    [corrupt] the store's own file is corrupt
    [decode_failed] a record could not be decoded
    [unsupported_application] the file at this path is not a Tekstide audit store
    [unsupported_schema] the store was written by a newer version of Tekstide
    [invalid_record] a stored record failed validation
    [invalid_query] the purge's own filters were not valid
    [invalid_migration] a schema migration failed
    [recovery_incomplete] a prior recovery did not finish
    [duplicate_event_conflict] a duplicate event id was found
    [missing_authorization] a record is missing its required authorization
   *[phase_conflict] a record conflicts with another of the same operation
}. Nothing was deleted.
# `what-the-audit-view-must-not-do.md` §6: a *query* against an otherwise
# healthy, open store can still fail -- distinct from `AuditHealth`, which
# tracks only open/write, never a read. `$reason` is a compile-time symbol
# (`error_reason_symbol`), never `AuditStoreErrorReason`'s own `Debug` text.
audit-view-load-error = Could not load events: { $reason ->
    [path] the audit directory could not be reached
    [io] a disk read failed
    [busy] the store was busy
    [read_only] the store is read-only
    [storage_full] storage is full
    [corrupt] the store's own file is corrupt
    [decode_failed] a record could not be decoded
    [unsupported_application] the file at this path is not a Tekstide audit store
    [unsupported_schema] the store was written by a newer version of Tekstide
    [invalid_record] a stored record failed validation
    [invalid_query] the current filters are not valid
    [invalid_migration] a schema migration failed
    [recovery_incomplete] a prior recovery did not finish
    [duplicate_event_conflict] a duplicate event id was found
    [missing_authorization] a record is missing its required authorization
   *[phase_conflict] a record conflicts with another of the same operation
}
# §1: a bounded page must not imply completeness it cannot demonstrate.
# The total this view's own `AuditStore::count_matching` call needs is a
# second, independent query that can itself fail even when the page above
# loaded fine -- `audit-view-count-unavailable` is the honest answer for
# that case, never a silent "nothing omitted."
audit-view-count-unavailable = Showing: { $kept } (the total could not be counted)
# D3: the existing wording (`agent::report::count_text`'s own
# "{kept} listed, {omitted} more not recorded"), reproduced here rather
# than a second idiom for the same honesty.
audit-view-bounded-notice = Showing: { $omitted ->
    [0] { $kept }
   *[other] { $kept } listed, { $omitted } more not recorded
}
# The filter buttons' own current-value labels. `$family`/`$outcome` are
# compile-time symbols (`family_filter_symbol`/`outcome_filter_symbol`,
# `"all"` when no filter is set) -- exhaustive by design in the Rust match
# that produces them, though this list itself is not (`ALL_FAMILIES`/
# `ALL_OUTCOMES`'s own doc names the disclosed gap: a new family or
# outcome is filterable only once this list and the Rust symbol match are
# both extended).
audit-view-family-label = Family: { $family ->
    [all] All
    [project_added] Project added
    [trust_change] Trust change
    [command_approval] Command approval
    [managed_process_lifecycle] Managed process lifecycle
    [plain_terminal_observation] Plain terminal observation
    [paste_blocked] Paste blocked
    [restricted_mode_blocked] Restricted mode blocked
    [root_access_blocked] Root access blocked
    [safe_close_decision] Safe close decision
    [sensitive_config_changed] Sensitive config changed
    [transcript_purge] Transcript purge
    [mimlys] mimlys
   *[audit_store_recovery] Audit store recovery
}
audit-view-outcome-label = Outcome: { $outcome ->
    [all] All
    [requested] Requested
    [authorized] Authorized
    [applied] Applied
    [failed] Failed
    [started] Started
    [terminated] Terminated
    [blocked] Blocked
    [cancelled] Cancelled
    [completed] Completed
    [nothing_to_confirm] Nothing to confirm
   *[anomaly] Anomaly
}
# `$project` is the project's own `display_name` (untrusted, project-
# controlled text) when `$has_project` is `yes`; an empty placeholder
# otherwise, unused by the `no` branch.
audit-view-project-label = Project: { $has_project ->
    [yes] { $project }
   *[no] All projects
}
# RFC-059 D1: one row per durable record. `$family`/`$outcome` are
# compile-time symbols (`family_symbol`/`outcome_symbol`, exhaustive --
# see their own doc); `$created_at`/`$project` are untrusted (quoted via
# `quote_untrusted`, even though both are already bounded ids/timestamps
# rather than attacker-shaped free text -- §3, no free-text column exists
# to need escaping from in the first place, this is the same caution
# `CatalogArgs::untrusted` costs nothing extra to apply anyway).
audit-view-row = { $created_at } · { $family ->
    [project_added] Project added
    [trust_change] Trust change
    [command_approval] Command approval
    [managed_process_lifecycle] Managed process lifecycle
    [plain_terminal_observation] Plain terminal observation
    [paste_blocked] Paste blocked
    [restricted_mode_blocked] Restricted mode blocked
    [root_access_blocked] Root access blocked
    [safe_close_decision] Safe close decision
    [sensitive_config_changed] Sensitive config changed
    [transcript_purge] Transcript purge
    [mimlys] mimlys
   *[audit_store_recovery] Audit store recovery
} · { $outcome ->
    [requested] Requested
    [authorized] Authorized
    [applied] Applied
    [failed] Failed
    [started] Started
    [terminated] Terminated
    [blocked] Blocked
    [cancelled] Cancelled
    [completed] Completed
    [nothing_to_confirm] Nothing to confirm
   *[anomaly] Anomaly
} · { $has_project ->
    [yes] project { $project }
   *[no] no project recorded
}

# RFC-059 PR-059-C, §4: the purge confirmation dialog -- `what-purge-must-
# remove.md`'s own required reading (RFC-033) names the two things any
# purge confirmation in this crate must state, "what disappears and that
# it cannot be undone." Scope is stated two ways, the same "affirmative
# and by exclusion" shape `transcript-purge-dialog-body` already uses:
# the title names it, and the body explicitly says what is and is not
# affected. `$count` is captured once, at dialog-open time
# (`AuditPurgeModal`'s own doc), the same "captured, not re-read" shape
# `TranscriptPurgeModal` already has.
audit-view-purge-dialog-title-project = Purge this project's audit records?
audit-view-purge-dialog-body-project = This permanently deletes { $count ->
    [0] no audit records
    [one] { $count } audit record
   *[other] { $count } audit records
} recorded for this project. Other projects are not affected. This cannot be undone.
audit-view-purge-dialog-title-global = Purge every audit record, for every project?
audit-view-purge-dialog-body-global = This permanently deletes { $count ->
    [0] no audit records
    [one] { $count } audit record
   *[other] { $count } audit records
} recorded across every project, open or closed. This cannot be undone.
# Review 532 Required: `AuditStore::has_applied_trust_grant` decides trust
# by querying the exact rows a purge deletes, so this is the consequence
# the body above does not otherwise say. Project scope: shown only when
# this specific project is trusted right now (`AuditPurgeModal::
# revokes_trust`, captured at open time) -- absent otherwise, since there
# is nothing to revoke. Global scope: shown unconditionally, since a
# closed, currently-trusted project cannot be checked from here and the
# claim is true regardless of whether any open project happens to be
# trusted at this moment.
audit-view-purge-dialog-trust-notice-project = This project is currently trusted. Purging its audit records removes the record that trust relies on: it will no longer be trusted, and Tekstide will ask you to grant trust again the next time this project is opened.
audit-view-purge-dialog-trust-notice-global = This also revokes trust for every project that currently has it, open or closed: each one will need to be granted trust again the next time it is opened.
audit-view-purge-dialog-purge = Purge
audit-view-purge-dialog-cancel = Cancel
audit-view-purge-dialog-hint = Tab/Shift+Tab moves focus; Enter activates; Escape always cancels.

# RFC-081 slice B (review 738, "The dialog's strings, for slice B"): quitting Tekstide asks first
# when something would be lost. A count, a project path or a file path that is substituted is
# shown escaped and bounded, as in the project close.
quit-dialog-title = Quit Tekstide?
quit-dialog-busy-terminals = { $count ->
    [one] 1 terminal is running something.
   *[other] { $count } terminals are running something.
}
quit-dialog-agent-runs = { $count ->
    [one] 1 agent run is in progress.
   *[other] { $count } agent runs are in progress.
}
quit-dialog-everything-ends = All terminals close, and the jobs in them end, including backgrounded ones.
quit-dialog-unsaved-kept = { $count ->
    [one] 1 file has unsaved changes. They are not saved to disk. Tekstide keeps them and offers them back when you reopen the project.
   *[other] { $count } files have unsaved changes. They are not saved to disk. Tekstide keeps them and offers them back when you reopen the project.
}
quit-dialog-unsaved-lost = { $count ->
    [one] 1 file has unsaved changes. They are not saved, and they will be lost.
   *[other] { $count } files have unsaved changes. They are not saved, and they will be lost.
}
quit-dialog-pending-approvals = { $count ->
    [one] 1 approval is waiting for your answer. It is dropped, and the agent run that asked ends.
   *[other] { $count } approvals are waiting for your answer. They are dropped, and the agent runs that asked end.
}
quit-dialog-review-ready = { $count ->
    [one] 1 change is waiting for review. The changed file stays on disk, but Tekstide will no longer list it for review.
   *[other] { $count } changes are waiting for review. The changed files stay on disk, but Tekstide will no longer list them for review.
}
quit-dialog-not-checked = { $count ->
    [one] 1 project could not be checked for running work.
   *[other] { $count } projects could not be checked for running work.
}
quit-dialog-projects-prefix = In:
quit-dialog-more = { $count ->
    [one] and 1 more
   *[other] and { $count } more
}
quit-dialog-kept = Transcripts and audit records are kept.
quit-dialog-quit = Quit
quit-dialog-cancel = Cancel
quit-dialog-hint = Tab/Shift+Tab moves focus; Enter activates; Escape always cancels.
quit-dialog-quitting = Quitting…

quit-dialog-recovery-failed-title = Unsaved changes could not be kept
quit-dialog-recovery-failed-body = { $count ->
    [one] Tekstide could not keep the unsaved changes of this file. Nothing has been closed yet.
   *[other] Tekstide could not keep the unsaved changes of these files. Nothing has been closed yet.
}
quit-dialog-recovery-failed-quit = Quit anyway
quit-dialog-recovery-failed-cancel = Cancel

quit-dialog-not-confirmed-title = Some processes may still be running
quit-dialog-not-confirmed-body = Tekstide could not confirm that everything started from its terminals ended. Some processes may still be running.
quit-dialog-not-confirmed-quit = Quit
quit-dialog-not-confirmed-hint = Enter or Escape closes Tekstide.

# RFC-083 T3 (review 763): the theme picker. The strings are the work order's, word for word, but for the
# two button labels (`-keep`, `-cancel`), which the order names (`Keep`, `Cancel`) and does not give keys.
keyboard-help-open-theme-picker = Choose the theme: dark, light, high contrast, or follow the system's setting
keyboard-help-next-terminal = Show the next terminal of this project
keyboard-help-previous-terminal = Show the previous terminal of this project
theme-picker-title = Theme
theme-picker-row = { $theme ->
    [dark] Dark, the default
    [light] Light
   *[high-contrast] High contrast: text at 7:1
}
theme-picker-in-use = (in use)
# RFC-083 T4 (review 765): the fourth row, which follows the system. The work order's words.
theme-picker-system-row = { $state ->
    [light] Follow the system: light, now
    [dark] Follow the system: dark, now
   *[not-said] Follow the system: it has not said, so dark
}
theme-picker-hint = Up and Down show each theme. Enter keeps the one shown. Escape returns to the theme in use.
theme-picker-will-write = { $exists ->
    [yes] Enter writes base = "{ $name }" into { $path }.
   *[no] Enter creates { $path }, holding only base = "{ $name }".
}
theme-picker-will-not-write = This is the theme in use. Enter closes this.
theme-picker-falls-back = { $count ->
    [one] Under this theme, one of your colors is not used: { $settings }. The Project Board says why once you keep it.
   *[other] Under this theme, { $count } of your colors are not used: { $settings }. The Project Board says why once you keep it.
}
theme-picker-written = Written: base = "{ $name }" in { $path }.
theme-picker-done-hint = Enter or Escape closes this.
theme-picker-refused = Not written, and the theme in use stays. { $reason ->
    [path-refused] Tekstide does not read a configuration file at { $path }, because it is a symbolic link or not a file, so it does not write one there.
    [cannot-read] { $path } could not be read.
    [does-not-parse] { $path } is not valid TOML, so Tekstide does not edit it.
    [changed-since-read] { $path } changed after Tekstide read it. Press { $reload_chord } to read it again, then choose again.
    [theme-not-a-section] In { $path }, theme is not a section, so Tekstide does not edit it.
    [edit-not-safe] Tekstide could not change only that line in { $path }, so it changed nothing.
   *[cannot-write] { $path } could not be written.
}
theme-picker-by-hand = To keep it, add this under [theme] yourself: base = "{ $name }"
theme-picker-keep = Keep
theme-picker-cancel = Cancel

# RFC-082 slice A, Part 1 (review 772): mimlys's questions in Tekstide, word for word as the
# work order gives them. Every substituted value is untrusted and is quoted by the caller
# (`text_safety::quote_untrusted`), except counts, `$seconds` and `$known`.
keyboard-help-open-mimlys = mimlys tasks of this project (needs an open project)
mimlys-heading = mimlys
mimlys-not-set-up = mimlys is not set up. Name its program in the [mimlys] section of your configuration file.
mimlys-confirm-title = Run mimlys?
mimlys-confirm-body = Your configuration file names { $executable } as mimlys. It was defined in { $path }. Nothing from that file has run yet this session.
mimlys-confirm-run = Run it
mimlys-confirm-cancel = Cancel
mimlys-not-found-in-directories = Tekstide looked for { $command } in { $searched } and found none it could run.
mimlys-not-found-at-path = Couldn't run mimlys at { $command }: it is missing or is not an executable file.
mimlys-version-refused = Tekstide works with mimlys from 0.16.0, up to but not including 2.0.0. { $command } says it is { $found }.
mimlys-version-unreadable = { $command } did not say its version in a form Tekstide reads: { $output }
mimlys-tier = mimlys says its tier is { $tier }, not full, so some of its tools are unavailable. mimlys status says why.
mimlys-daemon-not-running = mimlys's daemon is not running. Start it in a terminal of your own, with mimlys daemon start. Tekstide does not start it: a daemon takes the environment of whatever starts it, and the secrets your model needs are in yours.
mimlys-daemon-busy = mimlys's daemon is starting or ending. Try again in a moment.
mimlys-daemon-replaced = mimlys started a new daemon (process { $pid }) while Tekstide was talking to it. That daemon has Tekstide's small environment, not your terminal's. If your model needs a secret from your terminal, stop that daemon and start it again from there.
mimlys-untrusted = This project isn't trusted yet — grant trust to start a mimlys task.
mimlys-unreadable = Tekstide could not read mimlys's answer about this task. In a terminal of your own: { $command }
mimlys-refused = mimlys refused: { $message }
mimlys-path-not-utf8 = Tekstide can't give this path to mimlys, because it is not valid UTF-8: { $path }
mimlys-timed-out = mimlys did not answer within { $seconds } seconds.
mimlys-start-button = Start a task…
mimlys-empty = No mimlys task has been started here yet.
mimlys-tasks-go-on = These tasks run under mimlys's daemon. Closing this project, or Tekstide, does not stop them.
mimlys-tasks-listed = Only the tasks started here since this project was opened are listed. mimlys task list lists them all.
mimlys-task-state = { $known ->
    [yes] { $state }
   *[no] { $state } (unknown to this release)
}
mimlys-task-waits = { $waits ->
    [approval] waits for your approval
    [plan] waits for its plan to be approved
    [question] waits for your answer
    [unknown] waits for { $word } (unknown to this release)
   *[nothing] waits for nothing
}
mimlys-task-unfollowed-config = Tekstide stopped following this task when the configuration changed. mimlys's own commands still reach it.
mimlys-scope-mismatch = mimlys recorded this task for { $recorded }, not for this project ({ $project }). Tekstide stopped following it, and does not answer it.
mimlys-start-title = Start a mimlys task
mimlys-start-body = mimlys works on a private copy of { $project }. Your files change only when you promote its work, with mimlys promote.
mimlys-start-goal-label = Goal
mimlys-start-goal-too-long = The goal is longer than mimlys takes: at most 32,000 characters.
mimlys-start-start = Start
mimlys-start-cancel = Cancel
mimlys-start-hint = Enter starts; Shift+Enter adds a line; Tab/Shift+Tab moves focus; Escape always cancels.
mimlys-card-title = mimlys asks for your approval
mimlys-card-frame = This is mimlys's card, as mimlys wrote it.
mimlys-card-ids = Task { $task } · approval { $approval }
mimlys-card-goal = Goal: { $goal }
mimlys-card-arguments-heading = Every argument, in full, as mimlys gave it
mimlys-card-argument = { $name } = { $value }
mimlys-card-argument-resolved = { $name } = { $value } (resolved: { $resolved })
mimlys-card-reason-heading = The model's reason. Neither mimlys nor Tekstide checked it.
mimlys-card-no-reason = The model gave no reason.
mimlys-card-not-rated = Tekstide does not rate mimlys's actions. What the action does, and whether it can be undone, are mimlys's words, in its card above.
mimlys-card-asked-again = mimlys asked again: this card replaces the one you saw.
mimlys-card-answer-in-terminal = To answer, run one of these in a terminal of your own:
mimlys-card-copy = Copy
mimlys-card-too-large = This card is larger than Tekstide reads. In a terminal of your own: { $command }
mimlys-card-close = Close
mimlys-card-hint-read-only = Tab/Shift+Tab moves focus; Enter activates; Escape always closes.
mimlys-plan-title = mimlys waits for its plan to be approved
mimlys-plan-waits = Tekstide does not answer plans yet. To answer, run one of these in a terminal of your own:
mimlys-question-title = The model asks you a question
mimlys-question-heading = The model's question. Neither mimlys nor Tekstide checked it.
mimlys-question-waits = Tekstide does not answer questions yet. To answer, run this in a terminal of your own:
mimlys-card-approve = Approve
mimlys-card-reject = Reject
mimlys-card-reject-halt = Reject and halt
mimlys-card-note-label = Note for the model (optional)
mimlys-card-note-count = { $count } of 500 characters
mimlys-card-note-too-long = The note is longer than mimlys takes. Shorten it to 500 characters.
mimlys-card-cancel = Cancel
mimlys-card-hint = Tab/Shift+Tab moves focus; Enter activates; Escape always cancels.
mimlys-card-terminal-heading = Or answer in a terminal of your own:
mimlys-card-untrusted = This project isn't trusted, so Tekstide does not answer for it. To answer, run one of these in a terminal of your own:
mimlys-decision-sending = Sending your answer to mimlys…
mimlys-decision-done = { $decision ->
    [approve] Approved.
    [reject] Rejected.
   *[reject-halt] Rejected, and the task halted.
} mimlys has your answer.
mimlys-decision-elsewhere = This request was answered elsewhere, or asked again, so your answer decided nothing. This is what the task waits for now.
mimlys-decision-unknown = mimlys did not answer in time, so Tekstide does not know whether your answer was taken. This is what the task shows now.
mimlys-decision-not-recorded = Tekstide could not write its record of your answer, so it sent nothing. mimlys still waits for your answer.
project-board-mimlys-count = { $count ->
    [one] 1 mimlys task waiting for you
   *[other] { $count } mimlys tasks waiting for you
}
quit-dialog-mimlys-tasks = { $count ->
    [one] 1 mimlys task started from Tekstide goes on under mimlys's daemon. Answer what it asks with mimlys's own commands.
   *[other] { $count } mimlys tasks started from Tekstide go on under mimlys's daemon. Answer what they ask with mimlys's own commands.
}
