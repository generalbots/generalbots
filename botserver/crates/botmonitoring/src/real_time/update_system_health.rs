use super::*;
#[cfg(target_os = "linux")]
use botlib::security::SafeCommand;

impl MetricsCollector {
    pub async fn update_system_health(&self) {
        let now = Utc::now();

        let cpu_usage = self.collect_cpu_usage().await;
        let memory_usage = self.collect_memory_usage().await;
        let disk_usage = self.collect_disk_usage().await;

        let request_count = self.request_counter.load(Ordering::Relaxed);
        let error_count = self.error_counter.load(Ordering::Relaxed);
        let total_latency = self.total_latency_ms.load(Ordering::Relaxed);

        let uptime = (now - self.start_time).num_seconds() as u64;

        let stats = crate::policy::request_stats(request_count, error_count, total_latency, uptime);
        let error_rate = stats.error_rate_percent;
        let avg_latency = stats.average_latency_ms;
        let rps = stats.requests_per_second;

        let components = self.check_component_health().await;

        let overall_status = crate::policy::calculate_overall_status(
            cpu_usage,
            memory_usage,
            error_rate,
            &components,
            &crate::policy::HealthThresholds::default(),
        );

        let health = SystemHealth {
            status: overall_status,
            cpu_usage_percent: cpu_usage,
            memory_usage_percent: memory_usage,
            disk_usage_percent: disk_usage,
            active_connections: 0,
            requests_per_second: rps,
            error_rate_percent: error_rate,
            average_latency_ms: avg_latency,
            uptime_seconds: uptime,
            last_check: now,
            components,
        };

        {
            let mut h = self.health.write().await;
            *h = health.clone();
        }

        if let Err(e) = self
            .broadcast_tx
            .send(MonitoringMessage::HealthUpdate { health })
        {
            log::trace!("no health subscriber: {e}");
        }
    }

    async fn collect_cpu_usage(&self) -> f64 {
        #[cfg(target_os = "linux")]
        {
            if let Ok(contents) = tokio::fs::read_to_string("/proc/stat").await {
                if let Some(line) = contents.lines().next() {
                    let parts: Vec<&str> = line.split_whitespace().collect();
                    if parts.len() >= 5 {
                        let user: u64 = parts.get(1).and_then(|s| s.parse().ok()).unwrap_or(0);
                        let nice: u64 = parts.get(2).and_then(|s| s.parse().ok()).unwrap_or(0);
                        let system: u64 = parts.get(3).and_then(|s| s.parse().ok()).unwrap_or(0);
                        let idle: u64 = parts.get(4).and_then(|s| s.parse().ok()).unwrap_or(0);

                        let total = user + nice + system + idle;
                        let active = user + nice + system;

                        if total > 0 {
                            return (active as f64 / total as f64) * 100.0;
                        }
                    }
                }
            }
        }

        0.0
    }

    async fn collect_memory_usage(&self) -> f64 {
        #[cfg(target_os = "linux")]
        {
            if let Ok(contents) = tokio::fs::read_to_string("/proc/meminfo").await {
                let mut total: u64 = 0;
                let mut available: u64 = 0;

                for line in contents.lines() {
                    if line.starts_with("MemTotal:") {
                        total = line
                            .split_whitespace()
                            .nth(1)
                            .and_then(|s| s.parse().ok())
                            .unwrap_or(0);
                    } else if line.starts_with("MemAvailable:") {
                        available = line
                            .split_whitespace()
                            .nth(1)
                            .and_then(|s| s.parse().ok())
                            .unwrap_or(0);
                    }
                }

                if total > 0 {
                    return ((total - available) as f64 / total as f64) * 100.0;
                }
            }
        }

        0.0
    }

    async fn collect_disk_usage(&self) -> f64 {
        #[cfg(target_os = "linux")]
        {
            if let Ok(output) = SafeCommand::new("df")
                .and_then(|c| c.args(&["-h", "/"]))
                .and_then(|c| c.execute())
            {
                if let Ok(stdout) = String::from_utf8(output.stdout) {
                    if let Some(line) = stdout.lines().nth(1) {
                        let parts: Vec<&str> = line.split_whitespace().collect();
                        if let Some(usage_str) = parts.get(4) {
                            if let Ok(usage) = usage_str.trim_end_matches('%').parse::<f64>() {
                                return usage;
                            }
                        }
                    }
                }
            }
        }

        0.0
    }

    async fn check_component_health(&self) -> Vec<ComponentHealth> {
        let mut components = Vec::new();
        components.push(self.check_database_health().await);
        components.push(self.check_cache_health().await);
        components.push(self.check_vector_db_health().await);
        components.push(self.check_llm_health().await);
        components
    }

    async fn check_database_health(&self) -> ComponentHealth {
        let started = std::time::Instant::now();
        let probe = self.database_probe.clone();
        let healthy = tokio::task::spawn_blocking(move || probe()).await.unwrap_or(false);
        probe_component("database", healthy, elapsed_ms(started))
    }

    async fn check_cache_health(&self) -> ComponentHealth {
        let started = std::time::Instant::now();
        let probe = self.cache_probe.clone();
        let healthy = tokio::task::spawn_blocking(move || probe()).await.unwrap_or(false);
        probe_component("cache", healthy, elapsed_ms(started))
    }

    async fn check_vector_db_health(&self) -> ComponentHealth {
        let started = std::time::Instant::now();
        let healthy = probe_qdrant();
        probe_component("vector_db", healthy, elapsed_ms(started))
    }

    async fn check_llm_health(&self) -> ComponentHealth {
        let started = std::time::Instant::now();
        let healthy = crate::check_llm();
        probe_component("llm", healthy, elapsed_ms(started))
    }

    pub async fn get_health(&self) -> SystemHealth {
        let health = self.health.read().await;
        health.clone()
    }

    pub async fn get_metrics(&self) -> Vec<Metric> {
        let metrics = self.metrics.read().await;
        metrics.values().cloned().collect()
    }

    pub async fn get_metric(&self, name: &str) -> Option<Metric> {
        let metrics = self.metrics.read().await;
        metrics.get(name).cloned()
    }

    pub async fn get_metric_history(
        &self,
        name: &str,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> Vec<MetricDataPoint> {
        let metrics = self.metrics.read().await;

        if let Some(metric) = metrics.get(name) {
            metric
                .data_points
                .iter()
                .filter(|p| p.timestamp >= from && p.timestamp <= to)
                .cloned()
                .collect()
        } else {
            Vec::new()
        }
    }

    pub async fn get_dashboard(&self) -> DashboardResponse {
        DashboardResponse {
            metrics: self.get_metrics().await,
            health: self.get_health().await,
            active_alerts: self.get_active_alerts().await,
            recent_alerts: self.get_recent_alerts(10).await,
        }
    }
}

fn elapsed_ms(started: std::time::Instant) -> f64 {
    started.elapsed().as_secs_f64() * 1000.0
}

fn probe_qdrant() -> bool {
    let url = std::env::var("QDRANT_URL").ok();
    let (host, port) = match url
        .as_deref()
        .and_then(|value| crate::host_port_from_url(value, 6333))
    {
        Some(pair) => pair,
        None => return false,
    };
    let addr = format!("{host}:{port}");
    let socket: std::net::SocketAddr = match addr.parse() {
        Ok(socket) => socket,
        Err(_) => return false,
    };
    std::net::TcpStream::connect_timeout(&socket, std::time::Duration::from_millis(750)).is_ok()
}

/// Builds a component reading from a real probe result. A failed probe is
/// `Unhealthy` with an explicit message; it is never reported as healthy.
fn probe_component(name: &str, healthy: bool, latency_ms: f64) -> ComponentHealth {
    ComponentHealth {
        name: name.to_string(),
        status: if healthy {
            HealthStatus::Healthy
        } else {
            HealthStatus::Unhealthy
        },
        latency_ms: Some(latency_ms),
        message: if healthy {
            None
        } else {
            Some("connection refused".to_string())
        },
        last_check: Utc::now(),
    }
}

#[cfg(test)]
mod probe_tests {
    use super::*;

    #[tokio::test]
    async fn configured_pool_probes_take_precedence_over_process_urls() {
        let collector = MetricsCollector::new().with_pool_probes(|| true, || false);
        assert_eq!(collector.check_database_health().await.status, HealthStatus::Healthy);
        assert_eq!(collector.check_cache_health().await.status, HealthStatus::Unhealthy);
    }

    #[test]
    fn a_failed_probe_is_unhealthy_with_a_message() {
        let component = probe_component("database", false, 12.5);
        assert_eq!(component.status, HealthStatus::Unhealthy);
        assert_eq!(component.message.as_deref(), Some("connection refused"));
        assert_eq!(component.latency_ms, Some(12.5));
    }

    #[test]
    fn a_successful_probe_has_no_error_message() {
        let component = probe_component("cache", true, 0.4);
        assert_eq!(component.status, HealthStatus::Healthy);
        assert!(component.message.is_none());
    }
}
