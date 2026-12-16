use super::vibe_deploy_model::{
    text_at, DeployRequestKind, DeployModel, Opening, Pending,
};
use serde_json::Value;

impl DeployModel {
    pub fn resolve_request(&mut self, index: usize, payload: &Value) {
        let request = match self.requests.get(index) {
            Some(request) => request.clone(),
            None => return,
        };
        match request.kind {
            DeployRequestKind::StartRun { destination } => {
                let success = match payload.get("success").and_then(Value::as_bool) {
                    Some(flag) => flag,
                    None => false,
                };
                if !success {
                    let reason = match text_at(payload, "error") {
                        Some(value) => value,
                        None => "unknown".to_string(),
                    };
                    self.grid_html =
                        format!("Deploy start failed for {}: {reason}", destination.project_name);
                    return;
                }
                let run_id = text_at(payload, "run_id");
                let release = match text_at(payload, "release") {
                    Some(value) => Some(value),
                    None => match text_at(payload, "commit") {
                        Some(value) => Some(value),
                        None => match text_at(payload, "revision") {
                            Some(value) => Some(value),
                            None => run_id.clone(),
                        },
                    },
                };
                let mut destination = destination;
                destination.run_id = run_id.clone();
                destination.release = release;
                let run_reference = match &run_id {
                    Some(value) => value.clone(),
                    None => String::new(),
                };
                self.grid_html = format!(
                    "Deploy pipeline started for <b>{}</b> (run #{}) — approve stages in the Run Dock.",
                    destination.project_name,
                    if run_reference.is_empty() {
                        "?"
                    } else {
                        run_reference.as_str()
                    }
                );
                self.last_run = Some(Pending {
                    run_id: run_reference.clone(),
                    destination: destination.clone(),
                });
                self.wait_deploy_finished(&run_reference, 0, Some(destination));
            }
            DeployRequestKind::Poll {
                run_id,
                destination,
            } => {
                if let Some(reported) = text_at(payload, "project_id") {
                    if reported != destination.project_id {
                        self.grid_html = format!(
                            "Run #{run_id} belongs to another project — stopped before any promotion. Review the Run Dock."
                        );
                        return;
                    }
                }
                let run_state = match text_at(payload, "state") {
                    Some(state) => state,
                    None => String::new(),
                };
                if run_state == "completed" {
                    self.last_run = Some(Pending {
                        run_id: run_id.clone(),
                        destination: destination.clone(),
                    });
                    self.grid_html = format!(
                        "Pipeline completed for <b>{}</b> (run #{run_id}) — promoting the reviewed release…",
                        destination.project_name
                    );
                    if destination.kind == "bot" {
                        self.promote_bot_prod(&destination, &run_id);
                    } else {
                        self.open_app_tab("production", &destination, &run_id);
                    }
                } else if run_state == "failed"
                    || run_state == "cancelled"
                    || run_state == "aborted"
                {
                    let reason = match text_at(payload, "error") {
                        Some(value) => value,
                        None => "see Runner Log for details.".to_string(),
                    };
                    self.grid_html = format!(
                        "Pipeline {run_state} for <b>{}</b> (run #{run_id}): {reason}",
                        destination.project_name
                    );
                }
            }
            DeployRequestKind::Promote {
                destination,
                run_id,
            } => {
                let failed = match payload.get("success").and_then(Value::as_bool) {
                    Some(false) => true,
                    _ => false,
                };
                if failed {
                    let error = match text_at(payload, "error") {
                        Some(value) => value,
                        None => "promotion failed".to_string(),
                    };
                    self.pending_promotion = Some(Pending {
                        run_id: run_id.clone(),
                        destination: destination.clone(),
                    });
                    self.grid_html = format!(
                        "Pipeline completed for <b>{}</b> (run #{run_id}), but promotion failed: {error} <button type=\"button\" class=\"vibe-btn\" id=\"vibeDeployRetryPromote\">Retry promotion</button>",
                        destination.project_name
                    );
                    return;
                }
                self.pending_promotion = None;
                self.grid_html = format!(
                    "✅ Promotion complete for <b>{}</b> (run #{run_id}).",
                    destination.project_name
                );
                let slug = destination
                    .project_name
                    .to_lowercase()
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join("-");
                self.openings.push(Opening {
                    bot: slug,
                    bot_env: destination.env.clone(),
                });
            }
            DeployRequestKind::Preview {
                destination,
                run_id,
                popup_index,
            } => {
                let preview_url = text_at(payload, "preview_url");
                if let Some(popup) = self.popups.get_mut(popup_index) {
                    match &preview_url {
                        Some(url)
                            if url.starts_with("http://")
                                || url.starts_with("https://") =>
                        {
                            popup.href = url.clone();
                        }
                        _ => {
                            popup.closed = true;
                        }
                    }
                }
                match preview_url {
                    Some(url)
                        if url.starts_with("http://")
                            || url.starts_with("https://") =>
                    {
                        self.grid_html = format!(
                            "✅ Deployed for <b>{}</b> (run #{run_id}) — app opened.",
                            destination.project_name
                        );
                    }
                    _ => {
                        self.grid_html = format!(
                            "Deployed for <b>{}</b> (run #{run_id}), but no live URL was reported.",
                            destination.project_name
                        );
                    }
                }
            }
        }
    }
}
