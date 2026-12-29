//! The commands the card tells the user to run in a terminal of their own (Part 1: the only way to
//! answer), and how they are written so that copying one is safe.
//!
//! `<program>` is the resolved absolute path; `[--config F]` is there when `[mimlys] config` is
//! set. **An argument with a space or a shell character is single-quoted** (an embedded `'`
//! becomes `'\''`). Ids are shape-checked ([`MimlysId`]) and versions are numbers, so only the
//! program and the configuration path can need quoting.
//!
//! **A command that holds a control character is not offered for copying** ([`ShownCommand::copy`]
//! is `None`): a path with a line break in it would put two commands on the clipboard. It is still
//! shown, escaped.

use std::path::Path;

use super::MimlysId;
use crate::text_safety::is_untrusted_display_control;

/// A command line for a person to run: text, and whether it is safe to put on the clipboard.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ShownCommand {
    text: String,
}

impl ShownCommand {
    /// The command as it is to be run.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// The text for the clipboard: `None` if it holds a control character.
    pub fn copy(&self) -> Option<&str> {
        (!self.text.chars().any(is_untrusted_display_control)).then_some(self.text.as_str())
    }
}

/// `text` as one shell word: bare when it is only safe characters, otherwise in single quotes.
pub fn shell_word(text: &str) -> String {
    let safe = !text.is_empty()
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "_@%+=:,./-".contains(c));
    if safe {
        text.to_owned()
    } else {
        format!("'{}'", text.replace('\'', "'\\''"))
    }
}

/// What the commands start with: the program and the configuration.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CommandPrefix {
    program: String,
    config: Option<String>,
}

impl CommandPrefix {
    pub fn new(program: &Path, config: Option<&str>) -> Self {
        Self {
            program: shell_word(&program.display().to_string()),
            config: config.map(|config| format!("--config {}", shell_word(config))),
        }
    }

    fn command(&self, rest: &str) -> ShownCommand {
        let mut text = self.program.clone();
        if let Some(config) = &self.config {
            text.push(' ');
            text.push_str(config);
        }
        text.push(' ');
        text.push_str(rest);
        ShownCommand { text }
    }

    /// `<program> [--config F] approve <task> --approval <id>`.
    pub fn approve(&self, task: &MimlysId, approval: &MimlysId) -> ShownCommand {
        self.command(&format!("approve {task} --approval {approval}"))
    }

    /// `<program> [--config F] reject <task> --approval <id>`.
    pub fn reject(&self, task: &MimlysId, approval: &MimlysId) -> ShownCommand {
        self.command(&format!("reject {task} --approval {approval}"))
    }

    /// `<program> [--config F] approve <task> --plan <version>`.
    pub fn approve_plan(&self, task: &MimlysId, version: u64) -> ShownCommand {
        self.command(&format!("approve {task} --plan {version}"))
    }

    /// `<program> [--config F] reject <task> --plan <version>`.
    pub fn reject_plan(&self, task: &MimlysId, version: u64) -> ShownCommand {
        self.command(&format!("reject {task} --plan {version}"))
    }

    /// `<program> [--config F] answer <task> '<your answer>'`: the placeholder is written, in
    /// quotes, for the person to replace.
    pub fn answer(&self, task: &MimlysId) -> ShownCommand {
        self.command(&format!("answer {task} '<your answer>'"))
    }

    /// `<program> [--config F] task list`: where tasks Tekstide cannot read are listed.
    pub fn task_list(&self) -> ShownCommand {
        self.command("task list")
    }

    /// `<program> [--config F] task show <task>`: where a task Tekstide could not read is read.
    pub fn task_show(&self, task: &MimlysId) -> ShownCommand {
        self.command(&format!("task show {task}"))
    }
}

#[cfg(test)]
mod tests;
