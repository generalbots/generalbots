//! Legal, compliance, monitoring, scripting and people router merges.

use axum::Router;
use botcore::shared::state::AppState;
use std::sync::Arc;

pub(super) async fn merge_governance(app_state: &Arc<AppState>, sub_router: &mut Router<()>) {
    #[cfg(feature = "legal")]
    {
        let legal_pool = app_state.conn.clone();
        *sub_router = sub_router
            .clone()
            .merge(crate::legal::configure_legal_routes().with_state(Arc::new(legal_pool.clone())));
        *sub_router = sub_router
            .clone()
            .merge(crate::legal::configure_legal_ui_routes().with_state(Arc::new(legal_pool)));
    }

    #[cfg(feature = "compliance")]
    {
        let compliance_pool = app_state.conn.clone();
        *sub_router = sub_router.clone().merge(
            crate::compliance::configure_compliance_routes()
                .with_state(Arc::new(compliance_pool.clone())),
        );
        *sub_router = sub_router.clone().merge(
            crate::compliance::ui::configure_compliance_ui_routes()
                .with_state(Arc::new(compliance_pool.clone())),
        );
        *sub_router = sub_router.clone().merge(
            crate::compliance::dashboard::configure_dashboard_routes()
                .with_state(Arc::new(compliance_pool)),
        );
    }

    #[cfg(feature = "monitoring")]
    {
        struct MonitoringAppState {
            app_state: Arc<AppState>,
            collector: Arc<crate::monitoring::MetricsCollector>,
        }

        impl crate::monitoring::MonitoringState for MonitoringAppState {
            fn fixture_branch(
                &self,
                headers: &axum::http::HeaderMap,
                org_id: uuid::Uuid,
            ) -> Option<uuid::Uuid> {
                use botsecurity_core::tenant;
                use diesel::prelude::*;
                use diesel::sql_types::{Bool, Uuid as SqlUuid};

                #[derive(diesel::QueryableByName)]
                struct BranchScope {
                    #[diesel(sql_type = Bool)]
                    allowed: bool,
                }

                let mut conn = self.app_state.conn.get().ok()?;
                // Signed branch first, otherwise the verified session org's
                // first active branch. Validate both paths against the same org.
                let branch_id = tenant::branch_from_request(headers, &mut conn)
                    .filter(|id| !id.is_nil())?;
                let scope = diesel::sql_query(
                    "SELECT EXISTS (SELECT 1 FROM branches WHERE id = $1 AND org_id = $2 AND is_active = TRUE) AS allowed",
                )
                .bind::<SqlUuid, _>(branch_id)
                .bind::<SqlUuid, _>(org_id)
                .get_result::<BranchScope>(&mut conn)
                .ok()?;
                scope.allowed.then_some(branch_id)
            }

            fn active_session_count(&self) -> usize {
                self.active_session_sample().unwrap_or(0)
            }

            fn active_session_sample(&self) -> Result<usize, String> {
                use diesel::prelude::*;
                let mut conn = self
                    .app_state
                    .conn
                    .get()
                    .map_err(|error| format!("session count connection failed: {error}"))?;

                #[derive(diesel::QueryableByName)]
                struct CountResult {
                    #[diesel(sql_type = diesel::sql_types::BigInt)]
                    count: i64,
                }

                diesel::sql_query(
                    "SELECT COUNT(*) as count FROM user_sessions WHERE expires_at IS NULL OR expires_at > NOW()",
                )
                .get_result::<CountResult>(&mut conn)
                .map(|result| result.count.max(0) as usize)
                .map_err(|error| format!("session count query failed: {error}"))
            }

            fn is_db_healthy(&self) -> bool {
                use diesel::prelude::*;
                let mut conn = match self.app_state.conn.get() {
                    Ok(c) => c,
                    Err(_) => return false,
                };
                diesel::sql_query("SELECT 1").execute(&mut conn).is_ok()
            }

            fn metrics_collector(&self) -> Arc<crate::monitoring::MetricsCollector> {
                self.collector.clone()
            }

            fn dependencies(&self) -> Vec<crate::monitoring::DependencyStatus> {
                use std::time::Instant;
                let mut deps = Vec::new();

                // PostgreSQL
                {
                    let start = Instant::now();
                    let healthy = self.is_db_healthy();
                    let latency = start.elapsed().as_secs_f64() * 1000.0;
                    deps.push(crate::monitoring::DependencyStatus {
                        name: "PostgreSQL",
                        host: "postgres".to_string(),
                        healthy,
                        latency_ms: latency,
                    });
                }

                // Cache / Valkey
                if let Some(cache) = self.app_state.cache.as_ref() {
                    let start = Instant::now();
                    let healthy = cache
                        .get_connection_with_timeout(std::time::Duration::from_millis(750))
                        .and_then(|mut conn| redis::cmd("PING").query::<String>(&mut conn))
                        .map(|reply| reply.to_uppercase() == "PONG")
                        .unwrap_or(false);
                    let latency = start.elapsed().as_secs_f64() * 1000.0;
                    deps.push(crate::monitoring::DependencyStatus {
                        name: "Valkey",
                        host: "cache".to_string(),
                        healthy,
                        latency_ms: latency,
                    });
                }

                // OtterIO / Drive
                if let Some(drive) = self.app_state.drive.as_ref() {
                    let start = Instant::now();
                    let healthy = tokio::task::block_in_place(|| {
                        futures::executor::block_on(drive.list_all_buckets())
                            .map(|buckets| !buckets.is_empty())
                            .unwrap_or(false)
                    });
                    let latency = start.elapsed().as_secs_f64() * 1000.0;
                    deps.push(crate::monitoring::DependencyStatus {
                        name: "OtterIO",
                        host: "drive".to_string(),
                        healthy,
                        latency_ms: latency,
                    });
                }

                // LLM — #3243: the endpoint is the one Settings → Model stored.
                {
                    let url = botcore::config::llm_url();
                    let url = if url.trim().is_empty() { None } else { Some(url) };
                    let start = Instant::now();
                    let healthy = url
                        .and_then(|u| crate::monitoring::host_port_from_url(&u, 8081))
                        .and_then(|(host, port)| {
                            use std::net::{SocketAddr, TcpStream};
                            let addr: SocketAddr = format!("{host}:{port}").parse().ok()?;
                            Some(
                                TcpStream::connect_timeout(
                                    &addr,
                                    std::time::Duration::from_millis(750),
                                )
                                .is_ok(),
                            )
                        })
                        .unwrap_or(false);
                    let latency = start.elapsed().as_secs_f64() * 1000.0;
                    deps.push(crate::monitoring::DependencyStatus {
                        name: "LLM",
                        host: "llm".to_string(),
                        healthy,
                        latency_ms: latency,
                    });
                }

                deps
            }
        }

        let database = app_state.conn.clone();
        let cache = app_state.cache.clone();
        let timeout = std::time::Duration::from_millis(750);
        let collector = Arc::new(crate::monitoring::MetricsCollector::new().with_pool_probes(
            move || {
                use diesel::RunQueryDsl;
                database.get_timeout(timeout).is_ok_and(|mut conn| {
                    diesel::sql_query("SELECT 1").execute(&mut conn).is_ok()
                })
            },
            move || cache.as_ref().is_some_and(|pool| {
                pool.get_connection_with_timeout(timeout)
                    .and_then(|mut conn| redis::cmd("PING").query::<String>(&mut conn))
                    .is_ok_and(|reply| reply.eq_ignore_ascii_case("PONG"))
            }),
        ));
        {
            let c = collector.clone();
            tokio::spawn(async move {
                c.setup_default_alert_rules().await;
                c.start_background_collection().await;
            });
        }

        let monitoring_state = Arc::new(MonitoringAppState {
            app_state: app_state.clone(),
            collector: collector.clone(),
        });
        *sub_router = sub_router.clone().merge(
            crate::monitoring::configure::<
                MonitoringAppState,
                crate::monitoring::DefaultMonitoringUrls,
            >()
            .with_state(monitoring_state),
        );
        *sub_router = sub_router
            .clone()
            .merge(crate::monitoring::governance::configure_routes(collector));
    }

    #[cfg(feature = "scripting")]
    {
        *sub_router = sub_router.clone().merge(
            crate::basic::keywords::app_server::configure_app_server_routes()
                .with_state(app_state.clone()),
        );
    }

    #[cfg(feature = "people")]
    {
        *sub_router = sub_router.clone().merge(
            crate::basic::keywords::db_api::configure_db_routes().with_state(app_state.clone()),
        );
    }
}
