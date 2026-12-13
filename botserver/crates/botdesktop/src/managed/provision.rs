//! Background provisioning for managed desktops (#3434).
//!
//! Split from `routes/managed.rs` so the stage machine and the HTTP surface
//! stay independent. Every transition is persisted before the next step, which
//! is what lets the wizard poll and show where a desktop actually is.

use uuid::Uuid;

use crate::managed::{self, incus};
use crate::proxy::tcp_health_check;
use crate::routes::DbPool;
use tracing::warn;

/// The real stage machine; each transition is persisted before the next step
/// so the wizard can poll and show where provisioning is.
pub async fn run(
    pool: DbPool,
    id: Uuid,
    container: String,
    image: String,
    cpu: u32,
    memory_mb: u32,
    disk_gb: u32,
) {
    let still_wanted = || -> bool {
        matches!(
            managed::get(&pool, Uuid::nil(), true, id),
            Ok(Some(desktop)) if desktop.status != "deleting" && desktop.status != "deleted"
        )
    };

    if !still_wanted() {
        return;
    }
    if let Err(error) = managed::set_state(&pool, id, "provisioning", "launching", None, None) {
        warn!("managed desktops: {error}");
        return;
    }
    if let Err(error) = incus::launch(&container, &image, cpu, memory_mb, disk_gb).await {
        let _ = managed::set_state(&pool, id, "failed", "launching", Some(error.as_str()), None);
        try_cleanup(&pool, id, &container).await;
        return;
    }
    if !still_wanted() {
        let _ = incus::delete(&container).await;
        return;
    }
    if let Err(error) = managed::set_state(&pool, id, "starting", "starting", None, None) {
        warn!("managed desktops: {error}");
    }
    if let Err(error) = incus::start(&container).await {
        let _ = managed::set_state(&pool, id, "failed", "starting", Some(error.as_str()), None);
        return;
    }

    let mut address = None;
    for _ in 0..20 {
        if !still_wanted() {
            let _ = incus::delete(&container).await;
            return;
        }
        match incus::ipv4(&container).await {
            Ok(Some(ip)) => {
                address = Some(ip);
                break;
            }
            Ok(None) => {}
            Err(error) => {
                warn!("managed desktops: address probe failed: {error}");
            }
        }
        tokio::time::sleep(std::time::Duration::from_secs(3)).await;
    }
    let Some(ip) = address else {
        let _ = managed::set_state(
            &pool,
            id,
            "failed",
            "network",
            Some("the desktop started but never received a network address; check the Incus bridge and the container log (`incus info <name> --show-log`)"),
            None,
        );
        return;
    };
    let _ = managed::set_state(&pool, id, "provisioning", "vnc", None, Some(&ip));

    let mut reachable = false;
    for _ in 0..10 {
        if !still_wanted() {
            let _ = incus::delete(&container).await;
            return;
        }
        let (ok, _, _) = tcp_health_check(&ip, 5900).await;
        if ok {
            reachable = true;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_secs(3)).await;
    }
    if reachable {
        let _ = managed::set_state(&pool, id, "ready", "ready", None, Some(&ip));
    } else {
        let _ = managed::set_state(
            &pool,
            id,
            "failed",
            "vnc",
            Some("the container is running but the VNC endpoint (port 5900) is not reachable; install x11vnc/websockify in the image and retry"),
            Some(&ip),
        );
    }
}

async fn try_cleanup(pool: &DbPool, id: Uuid, container: &str) {
    if let Err(error) = incus::delete(container).await {
        warn!("managed desktops: cleanup of {container} failed: {error}");
    }
    let _ = managed::set_state(
        pool,
        id,
        "failed",
        "launching",
        Some("provisioning failed; the partial container was removed — retry from the desktop card"),
        None,
    );
}

