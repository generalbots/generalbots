//! Readiness probe scripts pushed into project containers.
//!
//! Kept in a pure module (no crate imports) so the botcheck regression can
//! execute the exact same Node, Python and shell probes used by `run_dev_app`
//! against disposable local apps. The optional second argument is the port
//! (default 3000 in the VM); tests pass an ephemeral port so they never depend
//! on host port 3000 being free.

pub(crate) const HEALTH_PROBE_JS: &str = r#"'use strict';
const net = require('net');
const http = require('http');
const mode = process.argv[2];
const port = Number(process.argv[3] || 3000);
if (mode === 'port-free') {
  const listener = net.createServer();
  listener.on('error', () => process.exit(1));
  listener.listen(port, '127.0.0.1', () => listener.close(() => process.exit(0)));
} else {
  let remaining = Number(mode || 20);
  function retry() {
    if (remaining <= 0) process.exit(1);
    else setTimeout(probe, 1000);
  }
  function probe() {
    remaining -= 1;
    const request = http.get({host: '127.0.0.1', port: port, timeout: 1000}, (response) => {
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
port="${2:-3000}"
if [ "$mode" = "port-free" ]; then
  if (exec 3<>/dev/tcp/127.0.0.1/"$port") 2>/dev/null; then
    exec 3>&- 3<&-
    exit 1
  fi
  exit 0
fi
remaining="${mode:-20}"
while [ "$remaining" -gt 0 ]; do
  if exec 3<>/dev/tcp/127.0.0.1/"$port" 2>/dev/null; then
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

/// Readiness probe for containers that have Python without Node.
pub(crate) const HEALTH_PROBE_PYTHON: &str = r#"import http.client, socket, sys, time
mode = sys.argv[1] if len(sys.argv) > 1 else "20"
port = int(sys.argv[2]) if len(sys.argv) > 2 else 3000
if mode == "port-free":
    with socket.socket() as listener:
        listener.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
        listener.bind(("127.0.0.1", port))
    sys.exit(0)
for _ in range(int(mode)):
    connection = http.client.HTTPConnection("127.0.0.1", port, timeout=1)
    try:
        connection.request("GET", "/")
        if 200 <= connection.getresponse().status < 500:
            sys.exit(0)
    except (OSError, http.client.HTTPException):
        pass
    finally:
        connection.close()
    time.sleep(1)
sys.exit(1)
"#;
