use log::info;
use std::net::SocketAddr;

use botcontracts::roles::{Surface, SurfaceSelection};

use crate::ui_server;

fn init_logging() {
    botlib::logging::init_compact_logger("info");
}

async fn shutdown_signal() {
    let ctrl_c = async {
        if let Err(e) = tokio::signal::ctrl_c().await {
            log::error!("Failed to install Ctrl+C handler: {e}");
        }
    };

    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut signal) => {
                signal.recv().await;
            }
            Err(e) => {
                log::error!("Failed to install SIGTERM handler: {e}");
            }
        }
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        () = ctrl_c => info!("Received Ctrl+C, shutting down..."),
        () = terminate => info!("Received SIGTERM, shutting down..."),
    }
}

#[tokio::main]
pub async fn run(args: &[String]) -> anyhow::Result<()> {
    init_logging();

    if args.iter().any(|arg| arg == "--help" || arg == "-h") {
        println!(
            "BotUI {}\n\nUsage: botui [--surface all|suite|cloud|login]\n\nPorts: BOTUI_PORT={} (Suite), BOTUI_CLOUD_PORT={} (Cloud), BOTUI_LOGIN_PORT={} (Login)",
            env!("CARGO_PKG_VERSION"),
            SurfaceSelection::DEFAULT_SUITE_PORT,
            SurfaceSelection::DEFAULT_CLOUD_PORT,
            SurfaceSelection::DEFAULT_LOGIN_PORT
        );
        return Ok(());
    }
    let selection = SurfaceSelection::parse_args(args).map_err(anyhow::Error::msg)?;
    let bindings = botscale::surfaces::plan_bindings(&selection).map_err(anyhow::Error::msg)?;

    let version = env!("CARGO_PKG_VERSION");
    info!(
        "BotUI {version} starting (surface={})...",
        selection.surface
    );

    let mut handles: Vec<tokio::task::JoinHandle<anyhow::Result<()>>> = Vec::new();
    for binding in bindings {
        let addr: SocketAddr = binding.addr;
        let app = match binding.surface {
            Surface::Suite => ui_server::configure_router(),
            Surface::Cloud => ui_server::configure_cloud_router(),
            Surface::Login => ui_server::configure_login_router(),
            Surface::All => continue,
        };
        let listener = tokio::net::TcpListener::bind(addr).await?;
        info!(
            "{} server listening on http://{addr} ({})",
            binding.label(),
            binding.env_var
        );
        handles.push(tokio::spawn(async move {
            axum::serve(
                listener,
                app.into_make_service_with_connect_info::<SocketAddr>(),
            )
            .with_graceful_shutdown(shutdown_signal())
            .await
            .map_err(anyhow::Error::from)
        }));
    }

    for handle in handles {
        match handle.await {
            Ok(result) => result?,
            Err(error) => return Err(anyhow::Error::new(error)),
        }
    }

    info!("BotUI shutdown complete");
    Ok(())
}
