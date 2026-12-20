//! Runtime role and UI surface selection contracts (#4567/#4568).

use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ExecutionRole {
    All,
    Gateway,
    Realtime,
    Office,
    Agents,
    Inference,
    Vibe,
    VibeHost,
    Mail,
    Scheduler,
    Integrations,
}

impl ExecutionRole {
    pub const ALL: [Self; 11] = [
        Self::All,
        Self::Gateway,
        Self::Realtime,
        Self::Office,
        Self::Agents,
        Self::Inference,
        Self::Vibe,
        Self::VibeHost,
        Self::Mail,
        Self::Scheduler,
        Self::Integrations,
    ];

    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Gateway => "gateway",
            Self::Realtime => "realtime",
            Self::Office => "office",
            Self::Agents => "agents",
            Self::Inference => "inference",
            Self::Vibe => "vibe",
            Self::VibeHost => "vibe-host",
            Self::Mail => "mail",
            Self::Scheduler => "scheduler",
            Self::Integrations => "integrations",
        }
    }

    #[must_use]
    pub fn default_binary(self) -> &'static str {
        match self {
            Self::All => "botserver",
            Self::Gateway => "botgateway",
            Self::Realtime => "botrealtime",
            Self::Office => "botoffice",
            Self::Agents => "botagents",
            Self::Inference => "botinference",
            Self::Vibe => "botvibe-control",
            Self::VibeHost => "botvibe-host",
            Self::Mail => "botmail",
            Self::Scheduler => "botscheduler",
            Self::Integrations => "botintegrationworker",
        }
    }

    /// Only gateway/realtime/all expose the public HTTP listener. Office-only
    /// workers and Vibe hosts never serve general HTTP traffic.
    #[must_use]
    pub fn serves_public_http(self) -> bool {
        matches!(self, Self::All | Self::Gateway | Self::Realtime)
    }

    #[must_use]
    pub fn runs_schedulers(self) -> bool {
        matches!(
            self,
            Self::All | Self::Scheduler | Self::Agents | Self::Mail | Self::Integrations
        )
    }

    #[must_use]
    pub fn runs_background_loops(self) -> bool {
        !matches!(self, Self::Gateway | Self::Realtime | Self::VibeHost)
    }

    #[must_use]
    pub fn owns_migrations(self) -> bool {
        matches!(self, Self::All | Self::Scheduler)
    }

    #[must_use]
    pub fn max_workers(self) -> u32 {
        match self {
            Self::All => 256,
            Self::Gateway | Self::Realtime => 128,
            Self::Office | Self::Agents => 256,
            Self::Inference => 128,
            Self::Vibe | Self::VibeHost | Self::Mail | Self::Scheduler | Self::Integrations => 64,
        }
    }

    #[must_use]
    pub fn capabilities(self) -> Vec<Capability> {
        match self {
            Self::All => Capability::ALL.to_vec(),
            Self::Gateway => vec![Capability::Http, Capability::Auth, Capability::Dispatch],
            Self::Realtime => vec![Capability::Realtime, Capability::Dispatch],
            Self::Office => vec![Capability::Office],
            Self::Agents => vec![Capability::Basic, Capability::Automation],
            Self::Inference => vec![Capability::Inference, Capability::Embeddings],
            Self::Vibe => vec![Capability::VibeControl],
            Self::VibeHost => vec![Capability::VibeHost],
            Self::Mail => vec![Capability::Mail],
            Self::Scheduler => vec![Capability::Scheduler],
            Self::Integrations => vec![Capability::Integrations],
        }
    }
}

impl fmt::Display for ExecutionRole {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for ExecutionRole {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let trimmed = value.trim();
        match trimmed {
            "all" => Ok(Self::All),
            "gateway" => Ok(Self::Gateway),
            "realtime" => Ok(Self::Realtime),
            "office" => Ok(Self::Office),
            "agents" => Ok(Self::Agents),
            "inference" => Ok(Self::Inference),
            "vibe" => Ok(Self::Vibe),
            "vibe-host" => Ok(Self::VibeHost),
            "mail" => Ok(Self::Mail),
            "scheduler" => Ok(Self::Scheduler),
            "integrations" => Ok(Self::Integrations),
            other => Err(format!("unknown role '{other}'; expected all|gateway|realtime|office|agents|inference|vibe|vibe-host|mail|scheduler|integrations")),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Capability {
    Http,
    Auth,
    Realtime,
    Dispatch,
    Office,
    Basic,
    Automation,
    Inference,
    Embeddings,
    VibeControl,
    VibeHost,
    Mail,
    Scheduler,
    Integrations,
}

impl Capability {
    pub const ALL: [Self; 14] = [
        Self::Http,
        Self::Auth,
        Self::Realtime,
        Self::Dispatch,
        Self::Office,
        Self::Basic,
        Self::Automation,
        Self::Inference,
        Self::Embeddings,
        Self::VibeControl,
        Self::VibeHost,
        Self::Mail,
        Self::Scheduler,
        Self::Integrations,
    ];

    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Http => "http",
            Self::Auth => "auth",
            Self::Realtime => "realtime",
            Self::Dispatch => "dispatch",
            Self::Office => "office",
            Self::Basic => "basic",
            Self::Automation => "automation",
            Self::Inference => "inference",
            Self::Embeddings => "embeddings",
            Self::VibeControl => "vibe-control",
            Self::VibeHost => "vibe-host",
            Self::Mail => "mail",
            Self::Scheduler => "scheduler",
            Self::Integrations => "integrations",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuntimeConfig {
    pub role: ExecutionRole,
    pub workers: u32,
    pub replica_id: String,
    pub bind_host: Option<String>,
}

impl RuntimeConfig {
    pub fn new(role: ExecutionRole, workers: u32, replica_id: impl Into<String>) -> Result<Self, String> {
        if workers == 0 {
            return Err("--workers must be at least 1".to_string());
        }
        if workers > role.max_workers() {
            return Err(format!(
                "--workers {workers} exceeds role {} limit {}",
                role.as_str(),
                role.max_workers()
            ));
        }
        let replica_id = replica_id.into();
        if replica_id.trim().is_empty() {
            return Err("replica id is required".to_string());
        }
        Ok(Self {
            role,
            workers,
            replica_id,
            bind_host: None,
        })
    }

    /// Parse optional `--role` and `--workers` flags. No flag means role `all`
    /// with one worker, preserving the existing launcher.
    pub fn parse_args(args: &[String]) -> Result<Self, String> {
        let mut role = ExecutionRole::All;
        let mut workers: Option<u32> = None;
        let mut replica_id = std::env::var("GB_REPLICA_ID")
            .or_else(|_| std::env::var("HOSTNAME"))
            .unwrap_or_else(|_| "local".to_string());
        let mut index = 0;
        while index < args.len() {
            let arg = args[index].as_str();
            if let Some(value) = arg.strip_prefix("--role=") {
                role = value.parse()?;
            } else if arg == "--role" {
                let value = args
                    .get(index + 1)
                    .ok_or_else(|| "--role requires a value".to_string())?;
                role = value.parse()?;
                index += 1;
            } else if let Some(value) = arg.strip_prefix("--workers=") {
                let parsed = value
                    .parse::<u32>()
                    .map_err(|_| format!("invalid --workers value '{value}'"))?;
                workers = Some(parsed);
            } else if arg == "--workers" {
                let value = args
                    .get(index + 1)
                    .ok_or_else(|| "--workers requires a value".to_string())?;
                let parsed = value
                    .parse::<u32>()
                    .map_err(|_| format!("invalid --workers value '{value}'"))?;
                workers = Some(parsed);
                index += 1;
            } else if let Some(value) = arg.strip_prefix("--replica-id=") {
                replica_id = value.to_string();
            } else if arg == "--replica-id" {
                let value = args
                    .get(index + 1)
                    .ok_or_else(|| "--replica-id requires a value".to_string())?;
                replica_id = value.clone();
                index += 1;
            }
            index += 1;
        }
        Self::new(role, workers.unwrap_or(1), replica_id)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Surface {
    All,
    Suite,
    Cloud,
    Login,
}

impl Surface {
    pub const ALL: [Self; 4] = [Self::All, Self::Suite, Self::Cloud, Self::Login];

    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Suite => "suite",
            Self::Cloud => "cloud",
            Self::Login => "login",
        }
    }
}

impl fmt::Display for Surface {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for Surface {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.trim() {
            "all" => Ok(Self::All),
            "suite" => Ok(Self::Suite),
            "cloud" => Ok(Self::Cloud),
            "login" => Ok(Self::Login),
            other => Err(format!(
                "unknown surface '{other}'; expected all|suite|cloud|login"
            )),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SurfaceSelection {
    pub surface: Surface,
    pub suite_port: u16,
    pub cloud_port: u16,
    pub login_port: u16,
}

impl SurfaceSelection {
    pub const DEFAULT_SUITE_PORT: u16 = 3000;
    pub const DEFAULT_CLOUD_PORT: u16 = 4000;
    pub const DEFAULT_LOGIN_PORT: u16 = 5000;

    /// Parse `--surface` once. Ports come from existing environment variables,
    /// preserving default behavior when the flag is omitted.
    pub fn parse_args(args: &[String]) -> Result<Self, String> {
        let mut surface = Surface::All;
        let mut index = 0;
        while index < args.len() {
            let arg = args[index].as_str();
            if let Some(value) = arg.strip_prefix("--surface=") {
                surface = value.parse()?;
            } else if arg == "--surface" {
                let value = args
                    .get(index + 1)
                    .ok_or_else(|| "--surface requires a value".to_string())?;
                surface = value.parse()?;
                index += 1;
            }
            index += 1;
        }
        let selection = Self {
            surface,
            suite_port: parse_port("BOTUI_PORT", Self::DEFAULT_SUITE_PORT)?,
            cloud_port: parse_port("BOTUI_CLOUD_PORT", Self::DEFAULT_CLOUD_PORT)?,
            login_port: parse_port("BOTUI_LOGIN_PORT", Self::DEFAULT_LOGIN_PORT)?,
        };
        selection.validate()?;
        Ok(selection)
    }

    #[must_use]
    pub fn includes(&self, surface: Surface) -> bool {
        self.surface == Surface::All || self.surface == surface
    }

    #[must_use]
    pub fn selected_surfaces(&self) -> Vec<Surface> {
        match self.surface {
            Surface::All => vec![Surface::Suite, Surface::Cloud, Surface::Login],
            other => vec![other],
        }
    }

    /// Collisions are validated only among selected listeners so an unselected
    /// surface's invalid/occupied port cannot take down another surface.
    pub fn validate(&self) -> Result<(), String> {
        let selected = self.selected_surfaces();
        let mut seen: Vec<(u16, Surface)> = Vec::new();
        for item in selected {
            let port = match item {
                Surface::Suite => self.suite_port,
                Surface::Cloud => self.cloud_port,
                Surface::Login => self.login_port,
                Surface::All => continue,
            };
            if port == 0 {
                return Err(format!("surface {} port cannot be 0", item.as_str()));
            }
            if let Some((_, previous)) = seen.iter().find(|(existing, _)| *existing == port) {
                return Err(format!(
                    "port {port} is selected by both {} and {}",
                    previous.as_str(),
                    item.as_str()
                ));
            }
            seen.push((port, item));
        }
        Ok(())
    }
}

fn parse_port(variable: &str, default: u16) -> Result<u16, String> {
    match std::env::var(variable) {
        Ok(raw) => raw
            .trim()
            .parse::<u16>()
            .map_err(|_| format!("invalid {variable} value '{raw}'")),
        Err(_) => Ok(default),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roles_parse_and_validate_workers() {
        let args = vec!["botserver".to_string(), "--role".to_string(), "office".to_string(), "--workers=4".to_string()];
        let config = RuntimeConfig::parse_args(&args).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(config.role, ExecutionRole::Office);
        assert_eq!(config.workers, 4);
        assert!(!config.role.serves_public_http());
        assert!(RuntimeConfig::parse_args(&["x".to_string(), "--role".to_string(), "bogus".to_string()]).is_err());
        assert!(RuntimeConfig::new(ExecutionRole::Gateway, 0, "r").is_err());
        assert!(RuntimeConfig::new(ExecutionRole::Office, 9999, "r").is_err());
    }

    #[test]
    fn gateway_serves_http_but_no_schedulers() {
        assert!(ExecutionRole::Gateway.serves_public_http());
        assert!(!ExecutionRole::Gateway.runs_schedulers());
        assert!(!ExecutionRole::VibeHost.serves_public_http());
        assert!(ExecutionRole::All.owns_migrations());
    }

    #[test]
    fn surface_selection_validates_only_selected_ports() {
        let selection = SurfaceSelection {
            surface: Surface::Cloud,
            suite_port: 4000,
            cloud_port: 4000,
            login_port: 4000,
        };
        assert!(selection.validate().is_ok());
        let all = SurfaceSelection {
            surface: Surface::All,
            suite_port: 3000,
            cloud_port: 4000,
            login_port: 5000,
        };
        assert!(all.validate().is_ok());
        let collision = SurfaceSelection {
            surface: Surface::All,
            suite_port: 3000,
            cloud_port: 3000,
            login_port: 5000,
        };
        assert!(collision.validate().is_err());
    }
}
