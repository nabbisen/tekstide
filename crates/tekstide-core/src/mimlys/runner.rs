//! The one way Tekstide runs mimlys, for every command (*Settled* 3).
//!
//! - **The program:** [`super::program`]'s, passed in already resolved. **The configuration:**
//!   `[mimlys] config`, passed as `--config <file>` before the command; **no `MIMLYS_*` variable
//!   is forwarded**, so what mimlys reads is what the file named and nothing from Tekstide's own
//!   surroundings.
//! - **The environment:** cleared first; then `PATH=/usr/bin:/bin`, `LANG` and `LC_ALL` set to
//!   `C.UTF-8`; then, from Tekstide's own environment and only when set, `HOME`, `USER`,
//!   `LOGNAME`, `XDG_CONFIG_HOME`, `XDG_DATA_HOME` and `XDG_RUNTIME_DIR`: the variables mimlys
//!   reads to find its configuration, its data and its daemon's socket, and (`USER`) the person it
//!   records as having decided. Nothing else is passed. **The forwarded environment is a
//!   parameter**, so no test sets the process's own.
//! - **Bounded, and off the interface's thread:** standard input null, descriptors closed on exec,
//!   a deadline after which the process is killed (60 s for `run`, 10 s for every other command),
//!   and a cap on what it may print (8 MiB for `task show`, 1 MiB for every other command). The
//!   caller runs [`Mimlys::invoke`] on a thread of its own; it blocks until the process is done.
//! - **What Tekstide passes is never read as an option** (*Settled* 4): the goal comes after `--`,
//!   a note is one `--note=<text>` argument, and an id is a [`MimlysId`] (a checked shape).

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use crate::runtime::bounded_process::{self, Bounds, RunFailure};

use super::MimlysId;
use super::decision::{Decision, Note};

/// `run`'s deadline: it may start a task and wait for the daemon's answer.
pub const RUN_DEADLINE: Duration = Duration::from_secs(60);
/// Every other command's.
pub const OTHER_DEADLINE: Duration = Duration::from_secs(10);
/// `task show` carries every argument of a request in full, so it may be large.
pub const TASK_SHOW_CAP: usize = 8 << 20;
/// Every other command's.
pub const OTHER_CAP: usize = 1 << 20;
/// How long, once mimlys has exited, its pipes are waited for: a program that starts a daemon may
/// leave it holding them, and must not hold Tekstide past the deadline with them.
const PIPE_GRACE: Duration = Duration::from_millis(300);

/// The variables passed on from Tekstide's own environment, when set.
pub const FORWARDED_VARIABLES: [&str; 6] = [
    "HOME",
    "USER",
    "LOGNAME",
    "XDG_CONFIG_HOME",
    "XDG_DATA_HOME",
    "XDG_RUNTIME_DIR",
];

/// The named variables that `source` has, and only those.
pub fn forwarded_environment(source: impl Fn(&str) -> Option<String>) -> Vec<(String, String)> {
    FORWARDED_VARIABLES
        .iter()
        .filter_map(|name| source(name).map(|value| ((*name).to_owned(), value)))
        .collect()
}

/// [`forwarded_environment`] of this process's own environment. Read where the runner is made,
/// never inside a test.
pub fn process_environment() -> Vec<(String, String)> {
    forwarded_environment(|name| std::env::var(name).ok())
}

/// One command, as Tekstide asks it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Invocation {
    /// `mimlys --version`: with no configuration, which it answers even when broken (Q11).
    Version,
    /// `status --json`.
    Status,
    /// `daemon status --json`: **only reads, and never starts a daemon.**
    DaemonStatus,
    /// `--json run --detach --scope <root> -- <goal>`, with the working directory at `<root>`.
    RunDetached { root: String, goal: String },
    /// `task show <task> --json`.
    TaskShow(MimlysId),
    /// `events <task> --json`, or with `--since <position>`.
    Events { task: MimlysId, since: Option<u64> },
    /// `--json approve|reject <task> --approval=<id> [--note=<text>] [--halt]`: **a decision**
    /// (Part 2). The approval id is the full one of the request on screen; the note is one
    /// argument, `--note=<text>`, so what it says can never be read as an option.
    Decide {
        task: MimlysId,
        approval: MimlysId,
        decision: Decision,
        note: Option<Note>,
    },
}

impl Invocation {
    /// What follows the program (and `--config <file>`).
    pub fn args(&self) -> Vec<String> {
        let strings = |parts: &[&str]| parts.iter().map(|part| (*part).to_owned()).collect();
        match self {
            Invocation::Version => strings(&["--version"]),
            Invocation::Status => strings(&["status", "--json"]),
            Invocation::DaemonStatus => strings(&["daemon", "status", "--json"]),
            Invocation::RunDetached { root, goal } => {
                let mut args: Vec<String> = strings(&["--json", "run", "--detach", "--scope"]);
                args.push(root.clone());
                // The goal is one argument, after `--`: it can never be read as an option, a grant
                // or a different scope, whatever it says.
                args.push("--".to_owned());
                args.push(goal.clone());
                args
            }
            Invocation::TaskShow(task) => {
                vec![
                    "task".into(),
                    "show".into(),
                    task.to_string(),
                    "--json".into(),
                ]
            }
            Invocation::Events { task, since } => {
                let mut args = vec!["events".into(), task.to_string(), "--json".into()];
                if let Some(since) = since {
                    args.push("--since".into());
                    args.push(since.to_string());
                }
                args
            }
            Invocation::Decide {
                task,
                approval,
                decision,
                note,
            } => {
                let mut args = vec![
                    "--json".to_owned(),
                    decision.verb().to_owned(),
                    task.to_string(),
                    format!("--approval={approval}"),
                ];
                if let Some(note) = note {
                    // One argument, with the equals sign: a note of `--halt` is `--note=--halt`.
                    args.push(format!("--note={}", note.as_str()));
                }
                if decision.halts() {
                    args.push("--halt".to_owned());
                }
                args
            }
        }
    }

    fn passes_configuration(&self) -> bool {
        !matches!(self, Invocation::Version)
    }

    fn deadline(&self) -> Duration {
        match self {
            Invocation::RunDetached { .. } => RUN_DEADLINE,
            _ => OTHER_DEADLINE,
        }
    }

    fn cap(&self) -> usize {
        match self {
            Invocation::TaskShow(_) => TASK_SHOW_CAP,
            _ => OTHER_CAP,
        }
    }

    /// `run` is in the project's root (`--scope` names it too); every other command is run from
    /// `/`, so that the directory Tekstide itself was started in is not an input.
    fn working_directory(&self) -> &Path {
        match self {
            Invocation::RunDetached { root, .. } => Path::new(root),
            _ => Path::new("/"),
        }
    }
}

/// What a command that ran to its end printed.
#[derive(Debug, Eq, PartialEq)]
pub struct Completed {
    /// `None`: ended by a signal.
    pub exit_code: Option<i32>,
    pub stdout: Vec<u8>,
}

/// A command that did not run to its end.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RunError {
    /// The process could not be started.
    CannotRun,
    /// The deadline passed. The process was killed.
    TimedOut { seconds: u64 },
    /// The process could not be waited on.
    Unwaitable,
    /// It printed more than its cap. Refused, not truncated and parsed.
    TooLarge,
}

/// Something that can run a command. The real one is [`Process`]; a test gives its own.
pub trait Mimlys {
    fn invoke(&self, invocation: &Invocation) -> Result<Completed, RunError>;
}

/// mimlys, as a program on this machine.
#[derive(Clone, Debug)]
pub struct Process {
    program: PathBuf,
    config: Option<String>,
    environment: Vec<(String, String)>,
}

impl Process {
    /// `program` is a resolved path ([`super::program::resolve`]); `environment` is
    /// [`process_environment`] (or a test's own).
    pub fn new(
        program: PathBuf,
        config: Option<String>,
        environment: Vec<(String, String)>,
    ) -> Self {
        Self {
            program,
            config,
            environment,
        }
    }

    /// The command that would run, **not yet started**: what the tests inspect.
    pub fn command(&self, invocation: &Invocation) -> Command {
        let mut command = Command::new(&self.program);
        if invocation.passes_configuration()
            && let Some(config) = &self.config
        {
            command.arg("--config").arg(config);
        }
        command.args(invocation.args());
        command.env_clear();
        command.env("PATH", "/usr/bin:/bin");
        command.env("LANG", "C.UTF-8");
        command.env("LC_ALL", "C.UTF-8");
        for (name, value) in &self.environment {
            // Only the named variables, whatever the caller handed over.
            if FORWARDED_VARIABLES.contains(&name.as_str()) {
                command.env(name, value);
            }
        }
        command.current_dir(invocation.working_directory());
        bounded_process::prepare(&mut command);
        command
    }
}

impl Mimlys for Process {
    fn invoke(&self, invocation: &Invocation) -> Result<Completed, RunError> {
        let bounds = Bounds {
            timeout: invocation.deadline(),
            max_bytes: invocation.cap(),
            reader_grace: Some(PIPE_GRACE),
        };
        match bounded_process::run(self.command(invocation), bounds, None) {
            Ok(output) if output.stdout_overflowed => Err(RunError::TooLarge),
            Ok(output) => Ok(Completed {
                exit_code: output.status.code(),
                stdout: output.stdout,
            }),
            Err(RunFailure::SpawnFailed) => Err(RunError::CannotRun),
            Err(RunFailure::TimedOut) => Err(RunError::TimedOut {
                seconds: invocation.deadline().as_secs(),
            }),
            Err(RunFailure::WaitFailed) => Err(RunError::Unwaitable),
        }
    }
}

#[cfg(test)]
mod tests;
