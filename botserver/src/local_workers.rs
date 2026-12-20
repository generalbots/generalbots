//! The gateway resolves Vault and completes migrations before starting the
//! local queue consumers. Each role is an executable next to the gateway.
use botcontracts::roles::ExecutionRole;
use std::{future::Future, io, process::Stdio, time::Duration};
use tokio::process::{Child, Command};

struct Workers(Vec<(&'static str, Child)>);

impl Workers {
    fn start(&mut self) -> io::Result<()> {
        let exe = std::env::current_exe()?;
        let database = botcore::shared::utils::get_database_url_sync().map_err(io::Error::other)?;
        for role in ExecutionRole::ALL {
            if role.serves_public_http() {
                continue;
            }
            let name = role.default_binary();
            let path = exe.with_file_name(format!("{name}{}", std::env::consts::EXE_SUFFIX));
            let child = Command::new(&path)
                .env("DATABASE_URL", &database)
                .env("GB_WORKER_PARENT_PIPE", "1")
                .stdin(Stdio::piped())
                .kill_on_drop(true)
                .spawn()
                .map_err(|error| {
                    io::Error::new(
                        error.kind(),
                        format!("starting {}: {error}", path.display()),
                    )
                })?;
            log::info!("Started {name} (pid {:?})", child.id());
            self.0.push((name, child));
        }
        Ok(())
    }

    async fn monitor(&mut self) -> io::Result<()> {
        loop {
            for (name, child) in &mut self.0 {
                if let Some(status) = child.try_wait()? {
                    return Err(io::Error::other(format!(
                        "local worker {name} exited: {status}"
                    )));
                }
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
    }

    async fn stop(&mut self) {
        // Close all control pipes first, then give in-flight jobs one shared
        // drain window. A crashed gateway closes the same pipes automatically.
        for (_, child) in &mut self.0 {
            drop(child.stdin.take());
        }
        let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
        for (name, child) in &mut self.0 {
            if !matches!(
                tokio::time::timeout_at(deadline, child.wait()).await,
                Ok(Ok(_))
            ) {
                log::warn!("Stopping {name} after drain timeout");
                let _ = child.kill().await;
            }
        }
    }
}

pub async fn serve(http: impl Future<Output = io::Result<()>>) -> io::Result<()> {
    let mut workers = Workers(Vec::new());
    let result = match workers.start() {
        Ok(()) => tokio::select! {
            result = http => result,
            result = workers.monitor() => result,
        },
        Err(error) => Err(error),
    };
    workers.stop().await;
    result
}
