//! The loopback approval probes use the Rust `botserver-tools` binary from
//! scripts/botcheck. Install the guest Linux build alongside botserver (even
//! on a Windows host), or bake it into the image at MODEL_PATH. Never search
//! PATH or a user workspace for a program that determines approval safety.

use std::time::Duration;

use botsecurity_core::error_sanitizer::SafeErrorResponse;

use crate::{vm, AgentService};

pub(crate) const MODEL_PATH: &str = "/usr/local/lib/gb/botserver-tools";

fn unavailable() -> SafeErrorResponse {
    SafeErrorResponse::new(
        "service_unavailable",
        "The workspace needs the Linux botserver-tools executable for the approval self-check",
    )
}

/// Copy through the Incus stdin pipe rather than putting a binary in argv.
/// Only publish a complete copy, and execute it as the unprivileged CLI user.
pub(crate) async fn stage(state: &AgentService, vm_name: &str) -> Result<(), SafeErrorResponse> {
    let path = std::env::current_exe()
        .map_err(|_| unavailable())?
        .with_file_name("botserver-tools");
    let (input, script) = match tokio::fs::read(path).await {
        Ok(bytes) if bytes.starts_with(b"\x7fELF") => {
            let script = format!(
                "set -eu; umask 022; mkdir -p /usr/local/lib/gb; \
                 tmp=$(mktemp {MODEL_PATH}.XXXXXX); trap 'rm -f \"$tmp\"' EXIT; \
                 cat > \"$tmp\"; test \"$(wc -c < \"$tmp\")\" -eq {}; \
                 chmod 755 \"$tmp\"; mv -fT \"$tmp\" {MODEL_PATH}",
                bytes.len()
            );
            (bytes, script)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (
            Vec::new(),
            format!(
                "test -n \"$(find {MODEL_PATH} -maxdepth 0 -type f -uid 0 \
                 -perm -001 -not -perm /022 -print)\""
            ),
        ),
        _ => return Err(unavailable()),
    };
    let (ok, _, _) =
        vm::exec_in_vm_with_input(state, vm_name, &script, input, Duration::from_secs(60)).await?;
    if ok {
        Ok(())
    } else {
        Err(unavailable())
    }
}
