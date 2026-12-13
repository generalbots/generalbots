//! Incus driver for managed desktops (#3434).
//!
//! Every invocation goes through the shared command guard (`SafeCommand`), so
//! the binary is allow-listed and each argument is validated. The Incus
//! lifecycle itself is the same one `botvibe` uses for project VMs — this
//! module only adds the desktop-specific image and limits.

use std::time::Duration;

use botsecurity_core::command_guard::SafeCommand;

const BIN: &str = "incus";
const DEADLINE: Duration = Duration::from_secs(180);

/// Human-readable reason and fix when the Incus CLI is not usable.
pub const INCUS_UNAVAILABLE: &str = "Incus is not available on this host. Install Incus and grant the botserver user access to the incus-admin group, then retry.";

async fn run(args: &[String], timeout: Duration) -> Result<String, String> {
    let mut command = SafeCommand::new(BIN).map_err(|e| format!("{INCUS_UNAVAILABLE} ({e})"))?;
    for arg in args {
        command = command
            .arg(arg)
            .map_err(|e| format!("incus argument rejected: {e}"))?;
    }
    let output = command
        .execute_async_with_timeout(timeout)
        .await
        .map_err(|e| format!("incus {args:?} failed to start: {e}"))?
        .ok_or_else(|| format!("incus {args:?} timed out after {}s", timeout.as_secs()))?;
    if output.status.success() {
        return Ok(String::from_utf8_lossy(&output.stdout).to_string());
    }
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    Err(explain(&stderr))
}

/// Turns the two common Incus failures into an actionable message.
fn explain(stderr: &str) -> String {
    let lower = stderr.to_ascii_lowercase();
    if lower.contains("image") && (lower.contains("not found") || lower.contains("no such")) {
        return format!(
            "{stderr} — the desktop image alias is missing. Build it once with \
             `incus image copy images:ubuntu/24.04/desktop local:<alias> --alias <alias>` \
             and install a VNC server (x11vnc/websockify) in the image, or set GB_VDI_IMAGE to an existing alias."
        );
    }
    if lower.contains("permission") || lower.contains("not authorized") || lower.contains("denied") {
        return format!(
            "{stderr} — the botserver user cannot manage Incus containers. Add it to the incus-admin group."
        );
    }
    if lower.contains("already exists") {
        return format!("{stderr} — a container with this name already exists; delete it or choose another name.");
    }
    stderr.to_string()
}

/// `incus version` — fast availability probe.
pub async fn available() -> bool {
    run(&["version".to_string()], Duration::from_secs(8))
        .await
        .is_ok()
}

/// Launches a container from the profile image with the profile limits.
pub async fn launch(
    name: &str,
    image: &str,
    cpu: u32,
    memory_mb: u32,
    disk_gb: u32,
) -> Result<(), String> {
    let args = vec![
        "launch".to_string(),
        image.to_string(),
        name.to_string(),
        "--config".to_string(),
        format!("limits.cpu={cpu}"),
        "--config".to_string(),
        format!("limits.memory={memory_mb}MiB"),
        "--config".to_string(),
        "security.nesting=true".to_string(),
        "--device".to_string(),
        format!("root,size={disk_gb}GiB"),
    ];
    run(&args, DEADLINE).await.map(|_| ())
}

pub async fn start(name: &str) -> Result<(), String> {
    run(&["start".to_string(), name.to_string()], DEADLINE)
        .await
        .map(|_| ())
}

pub async fn stop(name: &str) -> Result<(), String> {
    run(
        &[
            "stop".to_string(),
            name.to_string(),
            "--timeout".to_string(),
            "30".to_string(),
        ],
        DEADLINE,
    )
    .await
    .map(|_| ())
}

pub async fn delete(name: &str) -> Result<(), String> {
    run(
        &["delete".to_string(), "--force".to_string(), name.to_string()],
        DEADLINE,
    )
    .await
    .map(|_| ())
}

/// First IPv4 address of the container's `eth0`, if it has one yet.
pub async fn ipv4(name: &str) -> Result<Option<String>, String> {
    let raw = run(
        &[
            "list".to_string(),
            name.to_string(),
            "--format".to_string(),
            "json".to_string(),
        ],
        Duration::from_secs(15),
    )
    .await?;
    let value: serde_json::Value =
        serde_json::from_str(&raw).map_err(|e| format!("incus list output is not JSON: {e}"))?;
    let Some(entry) = value.as_array().and_then(|items| items.first()) else {
        return Ok(None);
    };
    let network = entry
        .get("state")
        .and_then(|state| state.get("network"))
        .and_then(|network| network.as_object());
    let Some(network) = network else { return Ok(None) };
    for (device, details) in network {
        if device.as_str() != "eth0" && !device.starts_with("eth") {
            continue;
        }
        let addresses = match details.get("addresses").and_then(|value| value.as_array()) {
            Some(addresses) => addresses,
            None => continue,
        };
        for address in addresses {
            let family = address.get("family").and_then(|value| value.as_str()).unwrap_or("");
            let scope = address.get("scope").and_then(|value| value.as_str()).unwrap_or("");
            if family == "inet" && scope == "global" {
                if let Some(value) = address.get("address").and_then(|value| value.as_str()) {
                    return Ok(Some(value.to_string()));
                }
            }
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::explain;

    #[test]
    fn a_missing_image_is_explained_with_the_build_command() {
        let message = explain("Error: Image not found");
        assert!(message.contains("incus image copy"), "{message}");
    }

    #[test]
    fn a_permission_error_points_at_the_group() {
        let message = explain("Error: not authorized");
        assert!(message.contains("incus-admin"), "{message}");
    }
}
