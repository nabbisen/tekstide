---
title: "Extensions, and a theme switcher: where Tekstide stands, and what three other editors do"
status: "**Assessment, 2026-12-19, by the reviewer,** on the owner's question. **Superseded the same day by the owner's direction:** extensions start now, with mimlys the first (RFC-082), and the theme switcher is accepted (RFC-083). *Where an extension system would fit* below is withdrawn, and kept as the record."
created: "2026-12-19"
---

# Extensions, and a theme switcher

## Does Tekstide support extensions today? No.

- **Nothing loads third-party code.** RFC-001 put *"user-installed third-party plugins"* and a public
  plugin registry outside the MVP.
- **The direction is written.** It is the owner's own *Appendix A: Extensibility and Plugin
  Architecture* (2026-07-04, `.git-exclude/specs/`):
  - plugins come after the MVP;
  - they are WebAssembly in a sandbox;
  - they get **no authority until a capability is granted** (deny by default), scoped to one
    project;
  - they provide **data, not UI**;
  - they can never override Restricted Mode, command approval, paste protection or the audit;
  - they arrive through a sequence of nine RFCs (P1–P9).

  **None of those RFCs is written.**
- **What exists that extends Tekstide without running third-party code inside it:**
  - AI CLI profiles defined in the configuration file;
  - keybindings, the theme's colours and the font, in the same file;
  - **the approval channel's adapter contract.** An outside program can answer Tekstide's approval
    protocol, and `reference_adapter` documents it. RFC-069 names it *"the extension point for anyone
    else"*.
- **One trace that can mislead.** A Restricted project's Project Board lists *"workspace plugin
  loading"* among its *"blocked automations"*. There is nothing to load, so the line blocks a
  feature that does not exist. A reader can take it as a sign that plugins exist. This is item U7
  in the open list.

## What the three editors do, read in their sources

The sources are in `.git-exclude/projects/refs-fn-extensions-plugins/`.

| | **VS Code** | **Zed** | **Geany** |
|---|---|---|---|
| **What an extension is** | JavaScript or TypeScript, run in a separate Node.js *extension host* process (`workbench/api/node/extensionHostProcess.ts`) | Rust compiled to WebAssembly, run in `wasmtime` with WASI (`extension_host`), against a versioned interface (`extension_api/wit/since_v0.x`). Themes, icon themes, languages and grammars can be **data only**. | A C shared library, loaded **into the editor's own process** (`plugins.c`, `g_module_open`) |
| **What it may do** | Anything the user may do: files, network, processes | Memory and files are sandboxed. Running programs, downloading and `npm install` are **capabilities** (`extension/src/capabilities.rs`). | Anything: it is the editor's own code |
| **The default grant** | Everything | **Everything:** the default settings grant `process:exec` for any command, `download_file` from any host, and `npm:install` of any package (`assets/settings/default.json`, `granted_extension_capabilities`) | Everything |
| **A crash** | Isolated in the extension host | Isolated in the sandbox | Takes the editor down |
| **An untrusted folder** | Workspace Trust: an extension declares whether it runs there (`untrustedWorkspaces`: yes, no or `limited`) | A project *Restricted Mode* exists, and holds back language servers, project settings and agent tools. The extension crates do not refer to it. **Not traced:** whether an extension's language server is held back through the language-server side. | None |

**What this teaches Tekstide.**
- **A sandbox is not a safety property by itself.** Zed has the strongest design of the three, and
  its default grants every extension the power to run any program. Convenience won at the default.
  Appendix A's *deny by default* is the property that matters, and it is the one most likely to be
  traded away later.
- **VS Code's model is *trust the publisher*.** That model does not fit a product whose whole
  purpose is not trusting what it opens.
- **Data-only extensions (Zed's themes and languages) run no code.** They are the safe first step,
  and Appendix A's open question 8 asks exactly that: *"Should themes be plugins or simple data files
  outside the plugin security model?"*

## Where an extension system would fit

**Withdrawn 2026-12-19: the owner denied *"not before 1.0"*.** The direction is RFC-082. The text below is kept as the record.

**Not before 1.0, in my judgement.**
- It is the largest new attack surface Tekstide could add, in a product defined by its trust
  boundaries.
- M14's final security review has not started (`security-review-m14.md`). It would then have to
  cover a plugin runtime, a grant model and a host API. Each is larger than any surface reviewed so
  far.
- The delivery plan's rule puts the untrue statements (open list, 3.1) first, and Windows support
  and the security review are both still ahead.

**What can be decided now at no cost:** Appendix A's question 8. If themes are plain data files,
outside the plugin model, the theme work below needs no plugin system and constrains none.

## The theme switcher

**Today:**
- One theme: the built-in dark one.
- The configuration file's `[theme]` section can change its seven colours, and `Ctrl+Alt+C`
  applies them without a restart.
- A guard refuses colours that would make text unreadable (4.5:1) or the focus border invisible
  (3:1), and says which ratio it measured.
- There are no other built-in themes, no light or high-contrast theme, nothing that follows the
  system's light or dark setting, and no switcher.

**What a switcher would be:**
- **A few built-in themes,** for example dark, light and high-contrast, each held to the same
  contrast guard.
- **A choice in the configuration and in the window.** A picker is a modal, so it inherits the
  modal keyboard rules.
- **Perhaps following the system's light or dark setting.**
- **Theme files as data,** if question 8 is answered that way, so a user can add a theme without
  editing the colours by hand.

**Its prerequisite is the scrollbar contrast gap** (open list, D4). Scrollbars take `iced`'s
default colours, which the guard cannot see. In a dark theme that gap is hidden. In a light or
high-contrast theme it would show at once, on the one control that tells a user a dialog has more
text. So the scrollbar's colours become theme roles first, and then a switcher can promise that
every theme it offers is readable.

**Its value is accessibility as much as taste.** A high-contrast theme serves users the default
does not. That fits the owner's rule that users must not be able to misunderstand: they must first
be able to see.
