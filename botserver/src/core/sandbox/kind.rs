//! Backend identity and the isolation contract each one carries (#3093).
//!
//! The kind is the name recorded on every run, the ledger and the run detail,
//! so it parses from a fixed set of values and never falls back to `local`
//! because a setting was misspelled.

use serde::{Deserialize, Serialize};
use std::fmt;

/// One execution backend for agent commands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SandboxBackendKind {
    /// Same host as botserver.
    Local,
    /// An Incus instance (`incus` CLI, `images:ubuntu/24.04`).
    Container,
    /// A remote exec session over the SSH transport.
    Ssh,
    /// A remote execution endpoint reached over HTTP.
    Serverless,
}

impl SandboxBackendKind {
    /// Every backend, in the order the run detail lists them.
    pub const ALL: [Self; 4] = [Self::Local, Self::Container, Self::Ssh, Self::Serverless];

    /// The stable machine name recorded on the run.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Local => "local",
            Self::Container => "container",
            Self::Ssh => "ssh",
            Self::Serverless => "serverless",
        }
    }

    /// Parses a machine name. Anything else — including the empty string — is
    /// `None`, so an unset or misspelled setting is a refusal, never local.
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "local" => Some(Self::Local),
            "container" => Some(Self::Container),
            "ssh" => Some(Self::Ssh),
            "serverless" => Some(Self::Serverless),
            _ => None,
        }
    }

    /// The isolation contract, surfaced verbatim on the run detail.
    pub fn isolation_contract(self) -> &'static str {
        match self {
            Self::Local => {
                "same host as botserver; the shared command allowlist is the only boundary"
            }
            Self::Container => {
                "one Incus instance launched from images:ubuntu/24.04, or the configured \
                 workspace instance"
            }
            Self::Ssh => "a remote exec session on the configured host; nothing runs on this host",
            Self::Serverless => {
                "a remote execution endpoint; the command never reaches this process"
            }
        }
    }
}

impl fmt::Display for SandboxBackendKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::SandboxBackendKind;

    #[test]
    fn every_name_round_trips() {
        for kind in SandboxBackendKind::ALL {
            assert_eq!(SandboxBackendKind::parse(kind.as_str()), Some(kind));
        }
    }

    #[test]
    fn an_unknown_or_blank_name_never_becomes_local() {
        assert_eq!(SandboxBackendKind::parse(""), None);
        assert_eq!(SandboxBackendKind::parse("  "), None);
        assert_eq!(
            SandboxBackendKind::parse("LOCAL "),
            Some(SandboxBackendKind::Local)
        );
        assert_eq!(SandboxBackendKind::parse("vm"), None);
        assert_eq!(SandboxBackendKind::parse("local2"), None);
    }

    #[test]
    fn every_backend_documents_its_boundary() {
        for kind in SandboxBackendKind::ALL {
            assert!(!kind.isolation_contract().is_empty());
        }
    }
}
