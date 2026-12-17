pub const STALE: &str = "The job or plan changed. Refresh the review.";
pub const LOADING: &str = "Reading the saved checkpoints…";
pub const READY: &str =
    "Resume continues untouched work. Use Retry failed separately for unresolved items.";
pub const RETRIES_READY: &str = "Resume includes the queued retries and untouched work.";
pub const UNVERIFIED: &str = "The paused plan could not be verified. Unknown counts are shown as dashes. Review the mapping and inventory before continuing.";
pub const UNAVAILABLE: &str = "The saved checkpoints could not be read. Refresh to try again.";
pub const DRY_RUN_STALE: &str = "The saved mapping or inventory has changed since the last dry run.";

#[derive(Clone, Debug, PartialEq)]
pub struct Scope {
    pub job_id: String,
    pub source: String,
    pub snapshot_id: String,
    pub mapping_version: String,
    pub mapping_dirty: bool,
}

impl Scope {
    pub fn initial() -> Self {
        Self {
            job_id: "job-4116".to_string(),
            source: "live".to_string(),
            snapshot_id: "snap-7".to_string(),
            mapping_version: "map-3".to_string(),
            mapping_dirty: false,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Surface {
    pub surface: String,
    pub checkpoint_at: Option<String>,
    pub confirmed: Option<i64>,
    pub unresolved: Option<i64>,
    pub untouched: Option<i64>,
    pub skipped: Option<i64>,
    pub unknown: Option<i64>,
    pub queued_retries: Option<i64>,
}

impl Surface {
    pub fn valid() -> Self {
        Self {
            surface: "files".to_string(),
            checkpoint_at: Some("2026-12-15T10:00:00Z".to_string()),
            confirmed: Some(40),
            unresolved: Some(2),
            untouched: Some(20),
            skipped: Some(0),
            unknown: Some(0),
            queued_retries: Some(0),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Projection {
    pub job_id: String,
    pub revision: String,
    pub plan_revision: String,
    pub can_continue: bool,
    pub plan_changed: bool,
    pub dry_run_stale: bool,
    pub newly_discovered: Option<i64>,
    pub surfaces: Vec<Surface>,
}

impl Projection {
    pub fn initial() -> Self {
        let mail = Surface {
            surface: "mail".to_string(),
            checkpoint_at: Some("2026-12-15T11:30:00Z".to_string()),
            confirmed: Some(20),
            unresolved: Some(3),
            untouched: Some(15),
            skipped: Some(0),
            unknown: Some(0),
            queued_retries: Some(2),
        };
        let files = Surface::valid();
        Self {
            job_id: "job-4116".to_string(),
            revision: "checkpoint-rev-1".to_string(),
            plan_revision: "plan-rev-1".to_string(),
            can_continue: true,
            plan_changed: false,
            dry_run_stale: false,
            newly_discovered: Some(3),
            surfaces: vec![files, mail],
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ConfirmBody {
    pub checkpoint_revision: String,
    pub plan_revision: String,
}

#[derive(Clone, Debug)]
pub struct Reviewed {
    pub scope: Scope,
    pub checkpoint_revision: String,
    pub plan_revision: String,
}

#[derive(Clone, Debug)]
pub struct SurfaceRow {
    pub surface: String,
    pub checkpoint: String,
    pub counts: String,
    pub retries: Option<String>,
}

fn count_text(value: Option<i64>) -> String {
    match value {
        Some(number) if number >= 0 => number.to_string(),
        _ => "—".to_string(),
    }
}

fn time_text(value: Option<&str>) -> String {
    match value {
        Some(text) if !text.is_empty() => text.to_string(),
        _ => "—".to_string(),
    }
}

fn paint_rows(projection: &Projection) -> (Vec<SurfaceRow>, String) {
    let rows: Vec<SurfaceRow> = projection
        .surfaces
        .iter()
        .map(|surface| {
            let counts = format!(
                "Confirmed {} · Unresolved {} · Untouched {} · Skipped {} · Unknown {}",
                count_text(surface.confirmed),
                count_text(surface.unresolved),
                count_text(surface.untouched),
                count_text(surface.skipped),
                count_text(surface.unknown)
            );
            let retries = match surface.queued_retries {
                Some(number) if number > 0 => Some(format!("Queued retries: {}", count_text(Some(number)))),
                _ => None,
            };
            SurfaceRow {
                surface: surface.surface.clone(),
                checkpoint: format!("Last checkpoint: {}", time_text(surface.checkpoint_at.as_deref())),
                counts,
                retries,
            }
        })
        .collect();
    let note = format!(
        "New work outside the paused plan: {}",
        count_text(projection.newly_discovered)
    );
    (rows, note)
}

pub struct ReviewUi {
    pub panel_hidden: bool,
    pub heading_focused: bool,
    pub trigger_focused: bool,
    pub status: String,
    pub rows: Vec<SurfaceRow>,
    pub note: Option<String>,
    pub confirm_disabled: bool,
    pub reviewed: Option<Reviewed>,
    pub preview_count: usize,
    pub bodies: Vec<ConfirmBody>,
    pub active_scope: Option<Scope>,
    pub requested_scope: Option<Scope>,
    pub generation: i64,
}

impl ReviewUi {
    pub fn new() -> Self {
        Self {
            panel_hidden: true,
            heading_focused: false,
            trigger_focused: false,
            status: String::new(),
            rows: Vec::new(),
            note: None,
            confirm_disabled: true,
            reviewed: None,
            preview_count: 0,
            bodies: Vec::new(),
            active_scope: None,
            requested_scope: None,
            generation: 0,
        }
    }

    pub fn reset(&mut self) {
        self.panel_hidden = true;
        self.heading_focused = false;
        self.trigger_focused = false;
        self.status.clear();
        self.rows.clear();
        self.note = None;
        self.confirm_disabled = true;
        self.reviewed = None;
        self.preview_count = 0;
        self.bodies.clear();
        self.active_scope = None;
        self.requested_scope = None;
        self.generation = 0;
    }

    pub fn open_start(&mut self, scope: &Scope) {
        self.generation += 1;
        self.requested_scope = Some(scope.clone());
        self.active_scope = Some(scope.clone());
        self.reviewed = None;
        self.confirm_disabled = true;
        self.rows.clear();
        self.note = None;
        let was_hidden = self.panel_hidden;
        self.panel_hidden = false;
        if was_hidden {
            self.heading_focused = true;
        }
        self.status = LOADING.to_string();
        self.preview_count += 1;
    }

    pub fn open_resolve(
        &mut self,
        projection: Option<&Projection>,
        current_scope: &Scope,
        job_state: &str,
    ) {
        let requested = match &self.requested_scope {
            Some(scope) => scope.clone(),
            None => return,
        };
        if projection.is_none() {
            self.status = UNAVAILABLE.to_string();
            self.confirm_disabled = true;
            self.rows.clear();
            self.note = None;
            return;
        }
        if &requested != current_scope {
            self.status = STALE.to_string();
            self.confirm_disabled = true;
            self.rows.clear();
            self.note = None;
            return;
        }
        let projection = match projection {
            Some(value) => value,
            None => return,
        };
        let (rows, note) = paint_rows(projection);
        self.rows = rows;
        self.note = Some(note);
        if projection.dry_run_stale {
            self.status = DRY_RUN_STALE.to_string();
            return;
        }
        if job_state == "paused"
            && projection.can_continue
            && !projection.revision.is_empty()
            && !projection.plan_revision.is_empty()
        {
            self.reviewed = Some(Reviewed {
                scope: requested.clone(),
                checkpoint_revision: projection.revision.clone(),
                plan_revision: projection.plan_revision.clone(),
            });
            self.confirm_disabled = false;
            self.status = if projection
                .surfaces
                .iter()
                .any(|surface| surface.queued_retries.unwrap_or(0) > 0)
            {
                RETRIES_READY.to_string()
            } else {
                READY.to_string()
            };
        } else {
            self.confirm_disabled = true;
            self.status = if projection.plan_changed {
                STALE.to_string()
            } else {
                UNVERIFIED.to_string()
            };
        }
    }

    pub fn open_fail(&mut self) {
        self.status = UNAVAILABLE.to_string();
        self.confirm_disabled = true;
        self.rows.clear();
        self.note = None;
    }

    pub fn close(&mut self, restore_focus: bool) {
        self.generation += 1;
        self.active_scope = None;
        self.reviewed = None;
        self.panel_hidden = true;
        self.rows.clear();
        self.note = None;
        if restore_focus {
            self.trigger_focused = true;
        }
    }

    pub fn confirm(
        &mut self,
        current_scope: &Scope,
        job_state: &str,
        projection: &Projection,
        resume_accepted: bool,
    ) {
        let reviewed = match self.reviewed.clone() {
            Some(value) => value,
            None => return,
        };
        if &reviewed.scope != current_scope || job_state != "paused" {
            self.open_start(current_scope);
            self.open_resolve(Some(projection), current_scope, job_state);
            return;
        }
        self.bodies.push(ConfirmBody {
            checkpoint_revision: reviewed.checkpoint_revision,
            plan_revision: reviewed.plan_revision,
        });
        self.reviewed = None;
        self.confirm_disabled = true;
        if resume_accepted {
            self.close(true);
        } else if !self.panel_hidden {
            self.open_start(current_scope);
            self.open_resolve(Some(projection), current_scope, job_state);
        }
    }

    pub fn close_reconcile(&mut self, current_scope: &Scope) {
        if let Some(active) = &self.active_scope {
            if active != current_scope {
                self.close(false);
            }
        }
    }
}
