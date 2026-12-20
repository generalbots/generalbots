//! App runtime bootstrap for deployed Incus containers.
//!
//! After the deploy gateway pushes an app artifact into `/opt/app/` and
//! starts the container, this module auto-detects the runtime (node, python,
//! rust, or static files), installs the runtime when missing, builds Rust
//! projects, and manages the app with a systemd unit (`app.service`) bound to
//! port 80 inside the container. Unsupported projects fail explicitly instead
//! of being served as a static fallback (#4521).

use std::time::Duration;

use base64::Engine;
use botlib::security::SafeCommand;

use super::gateway_server::GatewayState;

#[path = "gateway_runtime_config.rs"]
mod config;

/// Optional run overrides carried from Vibe's publish flow (#4521).
#[derive(Debug, Default, Clone)]
pub struct RuntimeOverrides {
    pub package_dir: Option<String>,
    pub entry: Option<String>,
    pub start_command: Option<String>,
}

/// Strict allowlist for a per-deployment PostgreSQL URL (#2652).
///
/// The gateway handler validates the same value, but the script boundary must
/// fail closed on its own: a caller that bypasses the HTTP handler must never
/// get a hostile value encoded into a root-written systemd unit (a decoded
/// `\nExecStartPre=…` would run as root when the service starts). Error
/// messages stay generic so no credential material is logged.
fn validate_database_url(url: &str) -> Result<(), String> {
    if url.is_empty()
        || url.len() > 512
        || (!url.starts_with("postgres://") && !url.starts_with("postgresql://"))
        || url.contains("UNIT")
        || url.chars().any(|c| {
            !(c.is_ascii_alphanumeric()
                || matches!(
                    c,
                    ':' | '/' | '@' | '?' | '=' | '.' | '_' | '+' | '~' | '%' | '-'
                ))
        })
    {
        return Err("invalid database_url: rejected at script boundary".to_string());
    }
    Ok(())
}

/// Quote a shell word safely: wrap in single quotes and escape each embedded
/// `'` as `'\''`, so the value cannot break out of its argument (#2652).
fn shell_single_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

pub fn validate_overrides(overrides: &RuntimeOverrides) -> Result<(), String> {
    config::runtime_config_lines(overrides).map(|_| ())
}

/// Bootstrap script executed inside the container via `incus exec bash -c`.
///
/// #1386/#2652 — the caller-supplied URL is never written verbatim into the
/// heredoc. It is validated first (fail closed), then base64-encoded (a strict
/// `[A-Za-z0-9+/=]` alphabet) and decoded by the shell while the unit file is
/// created, so a newline or heredoc terminator in the request cannot add
/// commands or systemd directives to the root shell script/unit.
#[cfg(test)]
fn bootstrap_script(database_url: Option<&str>) -> Result<String, String> {
    bootstrap_script_with_overrides(database_url, &RuntimeOverrides::default())
}

fn bootstrap_script_with_overrides(
    database_url: Option<&str>,
    overrides: &RuntimeOverrides,
) -> Result<String, String> {
    let db_env_line = match database_url {
        None => String::new(),
        Some(url) => {
            validate_database_url(url)?;
            let encoded = base64::engine::general_purpose::STANDARD.encode(url.as_bytes());
            format!(
                "Environment=DATABASE_URL=$(printf '%s' {} | base64 -d)",
                shell_single_quote(&encoded)
            )
        }
    };
    let runtime_config = config::runtime_config_lines(overrides)?;
    Ok(BOOTSTRAP_SCRIPT
        .replace("{DB_ENV_LINE}", &db_env_line)
        .replace("{RUNTIME_CONFIG}", &runtime_config))
}

#[cfg(test)]
mod db_env_tests {
    use super::{bootstrap_script, shell_single_quote, validate_database_url};

    #[test]
    fn url_never_appears_verbatim_in_generated_script() {
        let url = "postgresql://gb:secret@db.example:5432/app";
        let script = bootstrap_script(Some(url)).expect("legitimate URL");
        assert!(
            !script.contains(url),
            "raw URL must not reach the shell script"
        );
        assert!(script.contains("base64 -d"));
        assert!(!bootstrap_script(None)
            .expect("no URL")
            .contains("{DB_ENV_LINE}"));
    }

    #[test]
    fn hostile_urls_fail_closed() {
        for url in [
            "postgresql://u:p@db:5432/app\nUNIT\nid",
            "postgresql://u:p@db:5432/app\r\nExecStartPre=/bin/sh -c 'id'",
            "postgresql://u:p@db:5432/app\0id",
            "postgresql://u:p@db:5432/app$HOME",
            "postgresql://u:p@db:5432/app`id`",
            "postgresql://u:p@db:5432/app;id",
            "postgresql://u:p@db:5432/app&id",
            "postgresql://u:p@db:5432/app|id",
            "postgresql://u:p@db:5432/app'quoted'",
            "postgresql://u:p@db:5432/app with space",
            "mysql://db/app",
        ] {
            assert!(
                validate_database_url(url).is_err(),
                "hostile URL must be rejected: {url:?}"
            );
            assert!(
                bootstrap_script(Some(url)).is_err(),
                "hostile URL must never produce a script: {url:?}"
            );
        }
    }

    #[test]
    fn shell_single_quote_escapes_embedded_quotes() {
        assert_eq!(shell_single_quote("plain"), "'plain'");
        assert_eq!(shell_single_quote("a'b"), "'a'\\''b'");
        assert_eq!(shell_single_quote(""), "''");
    }
}

const BOOTSTRAP_SCRIPT: &str = r#"set -e
cd /opt/app || { echo "no /opt/app directory" >&2; exit 1; }
for f in *.tar.gz *.tgz; do [ -f "$f" ] || continue; tar -xzf "$f"; rm -f "$f"; done
{RUNTIME_CONFIG}
APP_DIR="/opt/app"
WORK_DIR="$APP_DIR"
if [ -n "$PACKAGE_DIR" ]; then
  WORK_DIR="$APP_DIR/$PACKAGE_DIR"
fi
if [ ! -d "$WORK_DIR" ]; then
  echo "ERROR: configured package directory '$PACKAGE_DIR' does not exist in /opt/app" >&2
  exit 1
fi
RUNTIME=""
START=""
RUST_MANIFEST=""
RUST_ROOT_WORKSPACE="0"

if [ -f "$WORK_DIR/Cargo.toml" ]; then
  RUNTIME="rust"
  RUST_MANIFEST="$WORK_DIR/Cargo.toml"
  if [ -z "$PACKAGE_DIR" ]; then RUST_ROOT_WORKSPACE="1"; fi
elif [ -z "$PACKAGE_DIR" ] && [ -f "$APP_DIR/Cargo.toml" ]; then
  RUNTIME="rust"
  RUST_MANIFEST="$APP_DIR/Cargo.toml"
  RUST_ROOT_WORKSPACE="1"
fi
if [ -n "$ENTRY" ]; then
  case "$ENTRY" in
    *.py) [ -z "$RUNTIME" ] && RUNTIME="python" ;;
    *.js|*.mjs|*.cjs) [ -z "$RUNTIME" ] && RUNTIME="node" ;;
  esac
fi
if [ -z "$RUNTIME" ] && [ -f "$WORK_DIR/package.json" ]; then RUNTIME="node"; fi
if [ -z "$RUNTIME" ] && [ -f "$WORK_DIR/requirements.txt" ]; then RUNTIME="python"; fi
if [ -z "$RUNTIME" ]; then
  for py in app.py main.py server.py; do
    if [ -f "$WORK_DIR/$py" ]; then RUNTIME="python"; break; fi
  done
fi
if [ -z "$RUNTIME" ] && [ -f "$WORK_DIR/manage.py" ]; then RUNTIME="python"; fi
if [ -z "$RUNTIME" ]; then
  CARGO_LIST=$(find "$APP_DIR" -path "$APP_DIR/target" -prune -o -name Cargo.toml -print 2>/dev/null | sort)
  CARGO_COUNT=$(printf '%s\n' "$CARGO_LIST" | grep -c 'Cargo.toml' || true)
  if [ "$CARGO_COUNT" -eq 1 ]; then
    RUST_MANIFEST="$CARGO_LIST"
    RUNTIME="rust"
    WORK_DIR=$(dirname "$RUST_MANIFEST")
  elif [ "$CARGO_COUNT" -gt 1 ]; then
    echo "ERROR: Cargo workspace contains multiple crates ($CARGO_LIST); set the crate/package directory and start command" >&2
    exit 1
  fi
fi
if [ "$RUNTIME" = "rust" ] && [ "$RUST_ROOT_WORKSPACE" = "1" ] && [ -z "$PACKAGE_DIR" ] && [ -z "$ENTRY" ] && [ -z "$START_COMMAND" ]; then
  if grep -q '^\[workspace\]' "$RUST_MANIFEST" 2>/dev/null && ! grep -q '^\[package\]' "$RUST_MANIFEST" 2>/dev/null; then
    echo "ERROR: Cargo workspace at repository root is not a single package; set the crate/package directory and start command" >&2
    exit 1
  fi
fi
if [ "$RUNTIME" = "rust" ]; then
  command -v cargo >/dev/null 2>&1 || { apt-get update -qq && apt-get install -y -qq cargo rustc build-essential; }
  if [ -n "$START_COMMAND" ]; then START="$START_COMMAND"; fi
  cargo build --release --quiet --manifest-path "$RUST_MANIFEST" --target-dir "$APP_DIR/target"
  if [ -z "$START" ]; then
    if [ -n "$ENTRY" ]; then
      if [ -x "$APP_DIR/$ENTRY" ]; then START="$APP_DIR/$ENTRY"; else
        echo "ERROR: configured Rust executable '$ENTRY' was not produced by cargo build" >&2
        exit 1
      fi
    else
      BIN=$(find "$APP_DIR/target/release" -maxdepth 1 -type f -executable ! -name '*.d' -printf '%T@ %p\n' 2>/dev/null | sort -rn | head -1 | cut -d' ' -f2-)
      if [ -z "$BIN" ]; then
        echo "ERROR: Cargo build produced no runnable binary under $WORK_DIR" >&2
        exit 1
      fi
      START="$BIN"
    fi
  fi
elif [ "$RUNTIME" = "node" ]; then
  command -v node >/dev/null 2>&1 || { apt-get update -qq && apt-get install -y -qq nodejs npm; }
  if [ -f "$WORK_DIR/package.json" ] && [ ! -d "$WORK_DIR/node_modules" ]; then
    (cd "$WORK_DIR" && npm install --no-audit --no-fund --silent)
  fi
  if [ -n "$START_COMMAND" ]; then START="$START_COMMAND"
  elif [ -n "$ENTRY" ]; then START="node $APP_DIR/$ENTRY"
  elif [ -f "$WORK_DIR/package.json" ] && node -e "const p=require(process.argv[1]);process.exit(p.scripts&&p.scripts.start?0:1)" "$WORK_DIR/package.json" 2>/dev/null; then START="npm start"
  elif [ -f "$WORK_DIR/server.js" ]; then START="node $WORK_DIR/server.js"
  elif [ -f "$WORK_DIR/index.js" ]; then START="node $WORK_DIR/index.js"
  elif [ -f "$WORK_DIR/app.js" ]; then START="node $WORK_DIR/app.js"
  else echo "ERROR: Node project has no runnable entry point" >&2; exit 1; fi
elif [ "$RUNTIME" = "python" ]; then
  command -v python3 >/dev/null 2>&1 || { apt-get update -qq && apt-get install -y -qq python3 python3-pip; }
  [ -f "$WORK_DIR/requirements.txt" ] && pip3 install -q -r "$WORK_DIR/requirements.txt" || true
  if [ -n "$START_COMMAND" ]; then START="$START_COMMAND"
  elif [ -n "$ENTRY" ]; then START="python3 $APP_DIR/$ENTRY"
  elif [ -f "$WORK_DIR/app.py" ]; then START="python3 $WORK_DIR/app.py"
  elif [ -f "$WORK_DIR/main.py" ]; then START="python3 $WORK_DIR/main.py"
  elif [ -f "$WORK_DIR/server.py" ]; then START="python3 $WORK_DIR/server.py"
  elif [ -f "$WORK_DIR/manage.py" ]; then START="python3 $WORK_DIR/manage.py runserver 0.0.0.0:80"
  else echo "ERROR: Python project has no runnable entry point" >&2; exit 1; fi
fi
if [ -z "$RUNTIME" ]; then
  if [ -f "$APP_DIR/index.html" ]; then
    RUNTIME=static
    command -v python3 >/dev/null 2>&1 || { apt-get update -qq && apt-get install -y -qq python3; }
    START="python3 -m http.server 80 --bind 0.0.0.0"
  else
    echo "ERROR: project is not runnable by any supported runtime (node, python, rust) and has no static index.html entry" >&2
    exit 1
  fi
fi
if [ "${START#./}" != "$START" ]; then START="$WORK_DIR/${START#./}"; fi
EXTRA_ENV_LINE=""
if [ "$RUNTIME" = "rust" ]; then EXTRA_ENV_LINE="Environment=CARGO_TARGET_DIR=$APP_DIR/target"; fi
cat > /etc/systemd/system/app.service <<UNIT
[Unit]
Description=GB deployed app ($RUNTIME)
After=network.target

[Service]
WorkingDirectory=$WORK_DIR
ExecStart=$START
Restart=always
RestartSec=3
Environment=PORT=80
$EXTRA_ENV_LINE
{DB_ENV_LINE}
StandardOutput=journal
StandardError=journal

[Install]
WantedBy=multi-user.target
UNIT
systemctl daemon-reload
systemctl enable app >/dev/null 2>&1 || true
systemctl restart app
for i in $(seq 1 30); do
  if (exec 3<>/dev/tcp/127.0.0.1/80) 2>/dev/null; then exec 3>&- 3<&-; echo "APP_READY on :80 ($RUNTIME: $START)"; exit 0; fi
  sleep 1
done
echo "WARN: app not answering on :80 yet - check with: journalctl -u app -n 50"
exit 0
"#;

/// Run a shell script inside the container via `incus exec`.
///
/// Retries briefly when the container was just started and exec is not yet
/// available. The script is passed as a single argument to `bash -c`, so no
/// quoting of the caller's content is required.
async fn run_incus_exec(
    state: &GatewayState,
    container_name: &str,
    script: &str,
) -> Result<String, String> {
    // #1297 — the container name originates from deploy requests; restrict it
    // to a safe charset before it reaches the incus argv.
    if container_name.is_empty()
        || !container_name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        || container_name.starts_with('-')
    {
        return Err(format!("invalid container name: {container_name}"));
    }
    let command = SafeCommand::new("incus")
        .and_then(|c| c.args(&["exec", container_name, "--", "bash", "-c"]))
        .and_then(|c| c.trusted_shell_script_arg(script))
        .and_then(|c| c.env("INCUS_SOCKET", &state.incus_socket))
        .map_err(|e| format!("Failed to build incus exec: {e}"))?;

    for attempt in 0..5 {
        let output = command
            .execute_async()
            .await
            .map_err(|e| format!("Failed to execute incus exec: {e}"))?;
        if output.status.success() {
            return Ok(String::from_utf8_lossy(&output.stdout).to_string());
        }
        let stderr = String::from_utf8_lossy(&output.stderr);
        if attempt < 4 && stderr.contains("not running") {
            tokio::time::sleep(Duration::from_secs(2)).await;
            continue;
        }
        return Err(format!("incus exec {container_name}: {stderr}"));
    }
    Err(format!("incus exec {container_name}: container not ready"))
}

/// Detect the app runtime inside the container and start it as a managed
/// systemd service bound to port 80.
///
/// The container must already be running with the artifact at `/opt/app/`.
/// Returns the bootstrap output (runtime detected + readiness) for logging.
pub async fn bootstrap_app_runtime(
    state: &GatewayState,
    container_name: &str,
    database_url: Option<&str>,
) -> Result<String, String> {
    bootstrap_app_runtime_with_overrides(
        state,
        container_name,
        database_url,
        &RuntimeOverrides::default(),
    )
    .await
}

pub async fn bootstrap_app_runtime_with_overrides(
    state: &GatewayState,
    container_name: &str,
    database_url: Option<&str>,
    overrides: &RuntimeOverrides,
) -> Result<String, String> {
    let script = bootstrap_script_with_overrides(database_url, overrides)?;
    let output = run_incus_exec(state, container_name, &script).await?;
    log::info!("Runtime bootstrap ({container_name}): {}", output.trim());
    Ok(output)
}
