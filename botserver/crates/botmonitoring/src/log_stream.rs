use crate::real_time::{Alert, MonitoringMessage, SystemHealth};
use crate::MonitoringState;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Extension, State};
use axum::http::StatusCode;
use axum::response::{Html, IntoResponse, Response};
use botsecurity_auth::auth_api::{AuthenticatedUser, Role};
use serde_json::json;
use std::sync::Arc;

/// Pure authorization predicate for the `/ws/logs` upgrade (#2858).
///
/// Kept free of I/O and framework types so the authorization boundary can be
/// unit-tested without a server, a database, or a token. `authenticated` is the
/// auth middleware's verified identity (JWT/session signature and expiry
/// already checked) and `roles` are the DB-resolved RBAC roles on that
/// identity. A socket is admitted only for an authenticated Admin/SuperAdmin:
/// an anonymous or non-admin caller never gets a log stream merely because
/// the RBAC route table marks `/ws/**` GET anonymous.
fn ws_logs_authorized(authenticated: bool, roles: &[Role]) -> bool {
    authenticated
        && roles
            .iter()
            .any(|role| matches!(role, Role::Admin | Role::SuperAdmin))
}

/// Authenticates and authorizes the handshake *before* the upgrade.
///
/// The `AuthenticatedUser` extension is only populated by the auth middleware
/// after it verified the caller's JWT/session, and the RBAC role resolver has
/// already upgraded DB-backed admins by the time this handler runs. Relying on
/// the HTTP path gate alone is not enough here: `/ws/**` is anonymous in the
/// RBAC table, so any authenticated user otherwise reached this stream.
pub async fn ws_logs<S: MonitoringState>(
    State(state): State<Arc<S>>,
    user: Option<Extension<AuthenticatedUser>>,
    ws: WebSocketUpgrade,
) -> Response {
    match user {
        None => (StatusCode::UNAUTHORIZED, "Authentication required").into_response(),
        Some(Extension(user)) if !ws_logs_authorized(user.is_authenticated(), &user.roles) => {
            log::warn!("/ws/logs handshake refused: an authenticated admin is required");
            (
                StatusCode::FORBIDDEN,
                "Admin access required for the monitoring log stream",
            )
                .into_response()
        }
        Some(_) => ws.on_upgrade(move |socket| handle_log_socket(socket, state)),
    }
}

/// One row of the polled log panel.
///
/// The live tail is the `/ws/logs` WebSocket; HTMX polling cannot consume a
/// socket, so the mounted `/api/monitoring/logs/stream` renders the same
/// monitoring events (health snapshots and alerts) as log rows (#3201).
#[derive(Debug, Clone)]
pub(crate) struct LogRow {
    pub timestamp: String,
    pub level: &'static str,
    pub service: &'static str,
    pub message: String,
}

/// `GET /api/monitoring/logs/stream` — the fragment the "System Logs" panel
/// polls every two seconds. Mounted next to `/ws/logs`; both describe the same
/// collector state.
pub async fn logs_stream<S: MonitoringState>(State(state): State<Arc<S>>) -> Html<String> {
    let collector = state.metrics_collector();
    let health = collector.get_health().await;
    let alerts = collector.get_recent_alerts(20).await;
    Html(render_log_rows(&log_rows(&health, &alerts)))
}

/// Builds the rows shown by the polled panel: recent alerts first, then the
/// current health snapshot (mirrors the sockets' event order).
pub(crate) fn log_rows(health: &SystemHealth, alerts: &[Alert]) -> Vec<LogRow> {
    let mut rows: Vec<LogRow> = alerts
        .iter()
        .map(|alert| LogRow {
            timestamp: alert.started_at.to_rfc3339(),
            level: "error",
            service: "alerts",
            message: format!("[{}] {}", alert.rule_name, alert.message),
        })
        .collect();

    rows.push(LogRow {
        timestamp: health.last_check.to_rfc3339(),
        level: if health.status == crate::HealthStatus::Healthy {
            "info"
        } else {
            "warn"
        },
        service: "monitoring",
        message: format!(
            "System health: {:?} (CPU {:.1}%, Mem {:.1}%, Disk {:.1}%)",
            health.status,
            health.cpu_usage_percent,
            health.memory_usage_percent,
            health.disk_usage_percent
        ),
    });

    rows
}

/// Renders the rows as the `log-entry` markup the panel appends.
pub(crate) fn render_log_rows(rows: &[LogRow]) -> String {
    let mut html = String::new();
    for row in rows {
        let level = escape_log_html(row.level);
        let message = escape_log_html(&row.message);
        html.push_str(&format!(
            r#"<div class="log-entry {level}"><span class="log-time">{time}</span><span class="log-level">{label}</span><span class="log-message">{service}: {message}</span></div>"#,
            level = level,
            time = escape_log_html(&row.timestamp),
            label = level.to_uppercase(),
            service = escape_log_html(row.service),
            message = message,
        ));
    }
    html
}

/// Escapes the values interpolated into the polled fragment. Alert rule names
/// and messages are tenant data, so they are never inserted raw.
fn escape_log_html(raw: &str) -> String {
    raw.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn admin_roles_are_admitted_when_authenticated() {
        assert!(ws_logs_authorized(true, &[Role::Admin]));
        assert!(ws_logs_authorized(true, &[Role::SuperAdmin]));
        assert!(ws_logs_authorized(true, &[Role::User, Role::Admin]));
    }

    #[test]
    fn non_admin_roles_are_refused() {
        assert!(!ws_logs_authorized(true, &[]));
        assert!(!ws_logs_authorized(true, &[Role::User]));
        assert!(!ws_logs_authorized(true, &[Role::Moderator]));
        assert!(!ws_logs_authorized(true, &[Role::User, Role::Moderator]));
        assert!(!ws_logs_authorized(true, &[Role::Service, Role::Bot]));
    }

    #[test]
    fn unauthenticated_callers_are_refused_even_with_an_admin_role() {
        assert!(!ws_logs_authorized(false, &[Role::Admin]));
        assert!(!ws_logs_authorized(false, &[Role::SuperAdmin]));
        assert!(!ws_logs_authorized(false, &[]));
    }

    #[test]
    fn the_polled_fragment_renders_escaped_rows() {
        let rows = vec![LogRow {
            timestamp: "2026-12-04T10:00:00+00:00".to_string(),
            level: "warn",
            service: "alerts",
            message: "<script>alert(1)</script>".to_string(),
        }];

        let html = render_log_rows(&rows);

        assert!(html.contains("log-entry warn"), "{html}");
        assert!(html.contains("WARN"), "{html}");
        assert!(html.contains("alerts:"), "{html}");
        assert!(html.contains("&lt;script&gt;"), "{html}");
        assert!(!html.contains("<script>"), "{html}");
    }

    #[test]
    fn an_empty_row_set_renders_nothing() {
        assert!(render_log_rows(&[]).is_empty());
    }
}

async fn handle_log_socket<S: MonitoringState>(mut socket: WebSocket, state: Arc<S>) {
    let collector = state.metrics_collector();
    let mut rx = collector.subscribe();

    let welcome = json!({
        "id": "monitoring-0",
        "timestamp": chrono::Utc::now().to_rfc3339(),
        "level": "info",
        "service": "monitoring",
        "message": "Monitoring log stream connected",
    });
    if socket
        .send(Message::Text(welcome.to_string()))
        .await
        .is_err()
    {
        return;
    }

    loop {
        tokio::select! {
            incoming = socket.recv() => {
                match incoming {
                    Some(Ok(Message::Close(_))) | None => break,
                    _ => {}
                }
            }
            event = rx.recv() => {
                match event {
                    Ok(MonitoringMessage::AlertFired { alert }) => {
                        let entry = json!({
                            "id": format!("alert-{}", alert.id),
                            "timestamp": alert.started_at.to_rfc3339(),
                            "level": "error",
                            "service": "alerts",
                            "message": format!("[{}] {}", alert.rule_name, alert.message),
                            "context": {
                                "severity": format!("{:?}", alert.severity),
                                "metric": alert.metric_name,
                                "value": alert.metric_value,
                            },
                        });
                        if socket.send(Message::Text(entry.to_string())).await.is_err() {
                            break;
                        }
                    }
                    Ok(MonitoringMessage::HealthUpdate { health }) => {
                        let status = format!("{:?}", health.status);
                        let level = if health.status == crate::HealthStatus::Healthy {
                            "info"
                        } else {
                            "warn"
                        };
                        let entry = json!({
                            "id": format!("health-{}", health.last_check.timestamp_millis()),
                            "timestamp": health.last_check.to_rfc3339(),
                            "level": level,
                            "service": "monitoring",
                            "message": format!(
                                "System health: {} (CPU {:.1}%, Mem {:.1}%, Disk {:.1}%)",
                                status, health.cpu_usage_percent, health.memory_usage_percent, health.disk_usage_percent
                            ),
                            "context": {
                                "cpu": health.cpu_usage_percent,
                                "memory": health.memory_usage_percent,
                                "disk": health.disk_usage_percent,
                                "latency_ms": health.average_latency_ms,
                            },
                        });
                        if socket.send(Message::Text(entry.to_string())).await.is_err() {
                            break;
                        }
                    }
                    Ok(MonitoringMessage::AlertResolved { alert_id }) => {
                        let entry = json!({
                            "id": format!("resolve-{}", alert_id),
                            "timestamp": chrono::Utc::now().to_rfc3339(),
                            "level": "info",
                            "service": "alerts",
                            "message": format!("Alert {alert_id} resolved"),
                        });
                        if socket.send(Message::Text(entry.to_string())).await.is_err() {
                            break;
                        }
                    }
                    Ok(_) => {}
                    Err(_) => break,
                }
            }
        }
    }
}
