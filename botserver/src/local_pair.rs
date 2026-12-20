//! Supervise the two public services without opening any listeners here.
use std::{io, path::PathBuf, time::Duration};
use tokio::process::{Child, Command};

/// Reuse a completed rootless install without requiring a shell wrapper.
/// Explicit, production and conventional stack locations always take priority.
pub fn discover_stack() -> io::Result<()> {
    use std::{env, path::Path};
    if [
        "BOTSERVER_STACK_PATH",
        "GBO_STACK_PATH",
        "DATABASE_URL",
        "VAULT_ADDR",
    ]
    .iter()
    .any(|key| env::var_os(key).is_some())
        || [
            ".env",
            "botserver-stack",
            "/opt/gbo/bin/botserver",
            "/opt/gbo/bin/.env",
        ]
        .iter()
        .any(|name| Path::new(name).exists())
    {
        return Ok(());
    }
    let prefix = env::var_os("GB_LOCAL_PREFIX")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(".local"));
    let stack = prefix.join("web-stack");
    if !stack.join(".provisioned").is_file() || !stack.join(".env").is_file() {
        return Ok(());
    }
    let stack = stack.canonicalize()?;
    // This runs before any runtime or worker threads are created.
    env::set_var("BOTSERVER_STACK_PATH", &stack);
    for (key, value) in [
        ("GB_SECRET_DIR", stack.join("conf/vault/credentials")),
        (
            "BOTSERVER_INSTALLERS_PATH",
            stack.join("botserver-installers"),
        ),
    ] {
        if env::var_os(key).is_none() {
            env::set_var(key, value);
        }
    }
    env::set_var("GB_ROOTLESS_WEB", "1");
    Ok(())
}

#[tokio::main(flavor = "current_thread")]
pub async fn run(gateway: PathBuf, realtime: PathBuf, args: &[String]) -> io::Result<()> {
    let mut api = Command::new(gateway)
        .args(args)
        .arg("--local-services")
        .kill_on_drop(true)
        .spawn()?;
    let mut web = Command::new(&realtime);
    // A packaged service may have a different working directory from its assets.
    if let Some(dir) = realtime.parent() {
        if dir.join("ui/suite").is_dir() {
            web.current_dir(dir);
        }
    }
    web.kill_on_drop(true);
    if std::env::var_os("BOTSERVER_URL").is_none() {
        if let Some(port) = std::env::var("PORT")
            .ok()
            .and_then(|s| s.parse::<u16>().ok())
        {
            web.env("BOTSERVER_URL", format!("http://127.0.0.1:{port}"));
        }
    }
    let mut ui = match web.spawn() {
        Ok(child) => child,
        Err(error) => {
            stop(&mut api).await;
            return Err(error);
        }
    };
    let result = tokio::select! {
        status = api.wait() => status.and_then(|s| {
            if s.success() { Ok(()) } else { Err(io::Error::other(format!("botgateway: {s}"))) }
        }),
        status = ui.wait() => status.and_then(|s| Err(io::Error::other(format!("botrealtime exited: {s}")))),
        () = bothttp_runtime::scale_runtime::wait_for_shutdown() => Ok(()),
    };
    tokio::join!(stop(&mut api), stop(&mut ui));
    result
}

async fn stop(child: &mut Child) {
    if let Some(id) = child.id() {
        #[cfg(unix)]
        {
            // Give the Axum listeners time to drain before forcing an exit.
            let _ = Command::new("/bin/kill")
                .arg("-TERM")
                .arg(id.to_string())
                .status()
                .await;
            if let Ok(Ok(_)) = tokio::time::timeout(Duration::from_secs(25), child.wait()).await {
                return;
            }
        }
        let _ = child.kill().await;
    }
}
