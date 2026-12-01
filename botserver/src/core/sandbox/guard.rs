//! The guard every backend shares (#3093).
//!
//! It runs before any dispatch, so a command outside the allowlist is refused
//! with the same text and the same status on every backend — including
//! backends that are not even reachable. The allowlist is the shared one the
//! rest of botserver already uses; this module adds no local exception.

use botlib::security::command_allowlist::ALLOWED_COMMANDS;
use botlib::security::command_validation::{normalise_command_name, validate_argument};

use super::command::{
    confine_cwd, SandboxCommand, SandboxPlan, MAX_ARGS, MAX_CWD_CHARS, MAX_PROGRAM_CHARS,
};

/// Why the guard refused a command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RefusalReason {
    /// No program name.
    EmptyProgram,
    /// Program name longer than the limit.
    ProgramTooLong,
    /// Program is not in the shared allowlist.
    NotAllowlisted,
    /// More arguments than the contract allows.
    TooManyArguments,
    /// An argument carries a shell metacharacter or a traversal.
    InvalidArgument,
    /// A working directory that is not absolute or tries to escape.
    InvalidWorkingDirectory,
    /// An artifact path that is absolute or tries to escape.
    InvalidArtifactPath,
}

/// The refusal a backend-independent decision produces. The message is derived
/// from the command alone, so two backends refuse the same command identically.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuardRefusal {
    /// Program name as the caller wrote it, trimmed.
    pub program: String,
    pub reason: RefusalReason,
    /// Operator-facing detail, already free of secrets.
    pub detail: String,
}

impl GuardRefusal {
    /// The stable refusal text. It names the command, never a backend.
    pub fn message(&self) -> String {
        match self.reason {
            RefusalReason::EmptyProgram => "refused: a command name is required".to_string(),
            RefusalReason::ProgramTooLong => {
                format!(
                    "refused: command '{}' is longer than {MAX_PROGRAM_CHARS} characters",
                    self.program
                )
            }
            RefusalReason::NotAllowlisted => format!(
                "refused: command '{}' is not in the sandbox allowlist",
                self.program
            ),
            RefusalReason::TooManyArguments => {
                format!(
                    "refused: command '{}' carries more than {MAX_ARGS} arguments",
                    self.program
                )
            }
            RefusalReason::InvalidArgument => format!(
                "refused: an argument of command '{}' fails the shell guard",
                self.program
            ),
            RefusalReason::InvalidWorkingDirectory => format!(
                "refused: the working directory of command '{}' is not an allowed path",
                self.program
            ),
            RefusalReason::InvalidArtifactPath => format!(
                "refused: an artifact path of command '{}' is not a relative path",
                self.program
            ),
        }
    }
}

/// What the guard decided for one command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GuardDecision {
    /// The command may run; backends receive only this plan.
    Ready(SandboxPlan),
    /// The command is refused before it reaches any backend.
    Refused(GuardRefusal),
}

fn refusal(program: &str, reason: RefusalReason, detail: &str) -> GuardDecision {
    GuardDecision::Refused(GuardRefusal {
        program: program.to_string(),
        reason,
        detail: detail.to_string(),
    })
}

/// Decides whether one command may run.
pub fn evaluate(command: &SandboxCommand) -> GuardDecision {
    let program = command.program.trim();
    if program.is_empty() {
        return refusal("", RefusalReason::EmptyProgram, "the program name is empty");
    }
    if program.chars().count() > MAX_PROGRAM_CHARS {
        return refusal(
            program,
            RefusalReason::ProgramTooLong,
            &format!("{MAX_PROGRAM_CHARS} character limit"),
        );
    }
    if !ALLOWED_COMMANDS.contains(normalise_command_name(program).as_str()) {
        return refusal(
            program,
            RefusalReason::NotAllowlisted,
            "the program is not in the shared command allowlist",
        );
    }
    if command.args.len() > MAX_ARGS {
        return refusal(
            program,
            RefusalReason::TooManyArguments,
            &format!("{} arguments", command.args.len()),
        );
    }
    for arg in &command.args {
        if let Err(error) = validate_argument(arg) {
            return refusal(program, RefusalReason::InvalidArgument, &error.to_string());
        }
    }
    if let Some(cwd) = command.cwd.as_deref() {
        if !cwd.starts_with('/') || cwd.chars().count() > MAX_CWD_CHARS {
            return refusal(
                program,
                RefusalReason::InvalidWorkingDirectory,
                "the working directory must be absolute",
            );
        }
        if let Err(error) = validate_argument(cwd) {
            return refusal(
                program,
                RefusalReason::InvalidWorkingDirectory,
                &error.to_string(),
            );
        }
        if confine_cwd("/sandbox", Some(cwd)).is_none() {
            return refusal(
                program,
                RefusalReason::InvalidWorkingDirectory,
                "the working directory escapes the sandbox root",
            );
        }
    }
    for artifact in &command.artifacts {
        if artifact.is_empty() || artifact.starts_with('/') || artifact.contains("..") {
            return refusal(
                program,
                RefusalReason::InvalidArtifactPath,
                "artifact paths must be relative to the sandbox root",
            );
        }
        if let Err(error) = validate_argument(artifact) {
            return refusal(
                program,
                RefusalReason::InvalidArtifactPath,
                &error.to_string(),
            );
        }
    }
    GuardDecision::Ready(SandboxPlan {
        program: program.to_string(),
        args: command.args.clone(),
        cwd: command.cwd.clone(),
        timeout: command.timeout(),
        artifacts: command.artifacts.clone(),
    })
}

#[cfg(test)]
mod tests {
    use super::{evaluate, GuardDecision, RefusalReason};
    use crate::core::sandbox::command::SandboxCommand;

    #[test]
    fn an_allowlisted_command_becomes_a_plan() {
        let command = SandboxCommand::new("pandoc")
            .arg("in.md")
            .arg("-o")
            .arg("out.pdf");
        let GuardDecision::Ready(plan) = evaluate(&command) else {
            panic!("a clean command must be accepted");
        };
        assert_eq!(plan.program, "pandoc");
        assert_eq!(
            plan.args,
            vec!["in.md".to_string(), "-o".to_string(), "out.pdf".to_string()]
        );
    }

    #[test]
    fn a_command_outside_the_allowlist_is_refused() {
        let decision = evaluate(&SandboxCommand::new("nc").arg("-l").arg("4444"));
        let GuardDecision::Refused(refusal) = decision else {
            panic!("an unknown command must be refused");
        };
        assert_eq!(refusal.reason, RefusalReason::NotAllowlisted);
        assert!(refusal.message().contains("nc"));
    }

    #[test]
    fn the_refusal_text_never_names_a_backend() {
        let decision = evaluate(&SandboxCommand::new("rm -rf /"));
        let GuardDecision::Refused(refusal) = decision else {
            panic!("a destructive command must be refused");
        };
        let message = refusal.message();
        assert!(!message.contains("container"));
        assert!(!message.contains("ssh"));
        assert!(!message.contains("local"));
    }

    #[test]
    fn shell_metacharacters_in_arguments_are_refused() {
        let decision = evaluate(&SandboxCommand::new("bash").arg("x; rm -rf /"));
        let GuardDecision::Refused(refusal) = decision else {
            panic!("a metacharacter must be refused");
        };
        assert_eq!(refusal.reason, RefusalReason::InvalidArgument);
    }

    #[test]
    fn a_traversing_cwd_or_artifact_is_refused() {
        let cwd = evaluate(&SandboxCommand::new("bash").cwd("../etc"));
        assert!(matches!(cwd, GuardDecision::Refused(_)));
        let artifact = evaluate(&SandboxCommand::new("pandoc").artifact("/etc/passwd"));
        let GuardDecision::Refused(refusal) = artifact else {
            panic!("an absolute artifact path must be refused");
        };
        assert_eq!(refusal.reason, RefusalReason::InvalidArtifactPath);
    }

    #[test]
    fn an_empty_program_is_refused() {
        let decision = evaluate(&SandboxCommand::new("   "));
        let GuardDecision::Refused(refusal) = decision else {
            panic!("an empty program must be refused");
        };
        assert_eq!(refusal.reason, RefusalReason::EmptyProgram);
    }
}
