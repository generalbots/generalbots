//! `vm_incus::health` — split per #1443 (AGENTS.md 450-line rule).

use super::*;

/// Health-check probe pushed into the dev container and run with `node`.
/// Checks for a free port before startup or waits for a usable HTTP response.
/// Kept as a FILE (not a `bash -c`
/// string) because the command guard rejects shell metacharacters in
/// arguments: `;`, `$`, `>` and `&` would make an inline probe fail to
/// spawn and wrongly classify every app as "not listening".
pub(crate) const HEALTH_PROBE_JS: &str = r#"'use strict';
const net = require('net');
const http = require('http');
const mode = process.argv[2];
if (mode === 'port-free') {
  const listener = net.createServer();
  listener.on('error', () => process.exit(1));
  listener.listen(3000, '127.0.0.1', () => listener.close(() => process.exit(0)));
} else {
  let remaining = Number(mode || 20);
  function retry() {
    if (remaining <= 0) process.exit(1);
    else setTimeout(probe, 1000);
  }
  function probe() {
    remaining -= 1;
    const request = http.get({host: '127.0.0.1', port: 3000, timeout: 1000}, (response) => {
      if (response.statusCode >= 200 && response.statusCode < 500) process.exit(0);
      response.destroy();
      retry();
    });
    request.on('timeout', () => request.destroy(new Error('timeout')));
    request.on('error', retry);
  }
  probe();
}
"#;

/// Readiness probe for Rust apps and containers without Node/Python: a bash
/// script using `/dev/tcp` to check the port is free or wait for an HTTP
/// response in the 200-499 range. Kept as a file so no shell metacharacter
/// enters the command line.
pub(crate) const HEALTH_PROBE_SH: &str = r#"mode="${1:-20}"
if [ "$mode" = "port-free" ]; then
  if (exec 3<>/dev/tcp/127.0.0.1/3000) 2>/dev/null; then
    exec 3>&- 3<&-
    exit 1
  fi
  exit 0
fi
remaining="${mode:-20}"
while [ "$remaining" -gt 0 ]; do
  if exec 3<>/dev/tcp/127.0.0.1/3000 2>/dev/null; then
    printf 'GET / HTTP/1.0\r\nHost: localhost\r\nConnection: close\r\n\r\n' >&3
    if read -r _proto code _rest <&3; then
      case "$code" in
        2??|3??|4??) exec 3>&- 3<&-; exit 0 ;;
      esac
    fi
    exec 3>&- 3<&-
  fi
  remaining=$((remaining - 1))
  sleep 1
done
exit 1
"#;

pub(crate) fn checked_run(
    program: &str,
    args: &[String],
    cwd: &std::path::Path,
    timeout: u64,
) -> Result<RunOutput, GuardError> {
    let output = run(program, args, cwd, timeout)?;
    if output.exit_code == Some(0) {
        return Ok(output);
    }
    let detail = output
        .stderr
        .lines()
        .chain(output.stdout.lines())
        .find(|line| !line.trim().is_empty())
        .unwrap_or("command failed")
        .chars()
        .take(300)
        .collect::<String>();
    Err(GuardError::Io(format!(
        "{program} exited with {:?}: {detail}",
        output.exit_code
    )))
}
