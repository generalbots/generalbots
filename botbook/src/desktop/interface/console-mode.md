# Console Mode 🟡 BETA

**What it is.** An older name for a terminal UI on botserver. The current tree has no console UI module: no console crate, no `gb-console` script and no `--console` flag in the suite. botserver is started as a service and observed through logs and the monitoring app.

**Open it.** Open a terminal on the host that runs botserver. There is no console-mode screen to open in the suite.

**Do this.** Start botserver non-interactively, read its log for errors, then use the monitoring app for live sessions and health.

## Starting Console Mode

Start the server process; there is no separate console launcher.

```bash
# Start botserver with console UI
# No console UI flag exists; run the server as a service and read its log.
./target/debug/botserver --noconsole
```

## Console Interface

The interface is the terminal log, not a full-screen widget. Look for `ERROR`, `WARN` and `[drive_monitor]` lines.

## Console Features

### Status Overview

Health is available through the API and the monitoring app, not through a terminal panel.

### Session Information

User sessions are recorded by botserver and surfaced in the monitoring app. The terminal log shows handshake identity lines.

### Component Status

Service state comes from the process manager and the health endpoint; the log records bootstrap failures.

## Keyboard Controls

There are no console-specific key bindings. Use your terminal's own scrolling and search.

## Console Output

| Log source | What it carries |
|---|---|
| `botserver.log` | API requests, errors, script execution, client navigation |
| `botui.log` | UI rendering and WebSocket connections |
| drive monitor lines | File sync and compilation |

## Using Console Mode

### Development

Run the binary from the repository root and keep the log in `/tmp/`. Use the browser for any UI check.

### Production

Run botserver under the service manager. Never replace a running binary in place; stop the service first.

## Limitations

- No full-screen terminal UI is implemented.
- No keyboard-driven session inspector is implemented.
- No console-only command set exists; use the API and BASIC keywords.

## Terminal Requirements

A normal shell with access to the log files is sufficient. No special terminal capability is required.

## Tips

1. Keep one terminal tailed on the log while testing.
2. Diagnose from the first error, not from a restart.
3. Confirm health with the API before opening the suite.

## Troubleshooting

### Console Not Updating

Expected: there is no live console panel. Tail the log file or open the monitoring app.

### Display Issues

The log is plain text. A terminal that cannot render it is a local terminal problem, not a product setting.

## Summary

Use logs for process diagnostics and the monitoring app for live state. The word "console mode" in older documentation does not name a shipped UI.

## Related

- [Monitoring Dashboard](./monitoring.md)
- [Suite User Manual](./suite-manual.md)
- [Chapter overview](./README.md)
