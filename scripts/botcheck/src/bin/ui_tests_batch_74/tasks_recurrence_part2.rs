use super::*;
use super::super::date_time::{
    add_days, days_from_civil, days_in_month, format_iso_ms, parse_hm, parse_iso_ms, parse_ymd,
    wall_to_utc_ms, weekday_of, DAY_MS,
};
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, HashMap, VecDeque};
#[derive(Clone, Debug)]
pub struct OccurrenceRecord {
    pub task_id: Option<String>,
    pub original_start_utc: String,
    pub start_utc: Option<String>,
    pub status: String,
}

#[derive(Clone, Debug)]
pub struct Series {
    pub id: String,
    pub revision: i64,
    pub title: String,
    pub assignee_id: Option<String>,
    pub schedule: Schedule,
    pub exceptions: HashMap<String, Exception>,
    pub occurrences: BTreeMap<String, OccurrenceRecord>,
    pub cancelled: bool,
}

impl Series {
    pub fn new(id: &str, revision: i64, schedule: Schedule) -> Self {
        Self {
            id: id.to_string(),
            revision,
            title: String::new(),
            assignee_id: None,
            schedule,
            exceptions: HashMap::new(),
            occurrences: BTreeMap::new(),
            cancelled: false,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Call {
    pub url: String,
    pub method: String,
    pub headers: HashMap<String, String>,
    pub body: Value,
}

#[derive(Clone, Debug)]
pub enum QueueReply {
    Reject(String),
    Ok(Option<String>),
}

#[derive(Clone, Debug)]
pub struct EditUpdate {
    pub key: String,
    pub task_id: Option<String>,
    pub payload: Value,
}

#[derive(Clone, Debug)]
pub struct EditPlan {
    pub updates: Vec<EditUpdate>,
    pub completed: Vec<String>,
    pub target: String,
    pub scope: String,
}

#[derive(Clone, Debug)]
pub struct EditResult {
    pub updated: usize,
    pub completed: Vec<String>,
}

pub struct SubmitOptions {
    pub title: String,
    pub assignee: String,
    pub schedule: Schedule,
    pub from_utc: i64,
    pub horizon_days: i64,
    pub series_id: String,
    pub exceptions: HashMap<String, Exception>,
    pub max: i64,
}

impl SubmitOptions {
    pub fn new(title: &str, schedule: Schedule, from_utc: i64, horizon_days: i64, series_id: &str) -> Self {
        Self {
            title: title.to_string(),
            assignee: String::new(),
            schedule,
            from_utc,
            horizon_days,
            series_id: series_id.to_string(),
            exceptions: HashMap::new(),
            max: 0,
        }
    }
}

#[derive(Clone, Debug)]
pub struct CreateResult {
    pub created: usize,
    pub planned: usize,
    pub series: Series,
}

#[derive(Clone, Debug)]
pub struct CreateError {
    pub message: String,
    pub created: usize,
    pub planned: usize,
}

pub struct RecurrenceWorld {
    series: HashMap<String, Series>,
    pub calls: Vec<Call>,
    queue: VecDeque<QueueReply>,
}

impl RecurrenceWorld {
    pub fn new() -> Self {
        Self {
            series: HashMap::new(),
            calls: Vec::new(),
            queue: VecDeque::new(),
        }
    }

    pub fn queue_reject(&mut self, message: &str) {
        self.queue.push_back(QueueReply::Reject(message.to_string()));
    }

    pub fn save_series(&mut self, series: Series) -> Series {
        self.series.insert(series.id.clone(), series.clone());
        series
    }

    pub fn get_series(&self, series_id: &str) -> Option<&Series> {
        self.series.get(series_id)
    }

    pub fn plan_materialization(
        &self,
        series: &Series,
        from_utc: Option<i64>,
        horizon_days: i64,
        max: i64,
    ) -> Vec<Occurrence> {
        let limit = if max > 0 { max } else { 366 };
        let horizon = if horizon_days > 0 { horizon_days } else { 90 };
        generate(
            &series.schedule,
            limit,
            &GenerateOptions {
                exceptions: series.exceptions.clone(),
                from_utc,
                horizon_days: horizon,
            },
        )
    }

    pub fn build_task_payload(
        &self,
        title: &str,
        assignee: &str,
        series: &Series,
        slot: &Occurrence,
    ) -> Value {
        let mut map = Map::new();
        map.insert("title".to_string(), json!(title));
        if !assignee.is_empty() {
            map.insert("assignee_id".to_string(), json!(assignee));
        }
        map.insert("series_id".to_string(), json!(series.id));
        map.insert("occurrence_start".to_string(), json!(slot.original_start_utc));
        map.insert("occurrence_start_utc".to_string(), json!(slot.start_utc));
        map.insert(
            "recurrence".to_string(),
            json!({
                "repeat": series.schedule.repeat,
                "timezone": series.schedule.timezone,
                "original_start_utc": slot.original_start_utc
            }),
        );
        Value::Object(map)
    }

    fn headers(idempotency_key: Option<&str>) -> HashMap<String, String> {
        let mut headers = HashMap::new();
        headers.insert(
            "Content-Type".to_string(),
            "application/json".to_string(),
        );
        if let Some(key) = idempotency_key {
            headers.insert("Idempotency-Key".to_string(), key.to_string());
        }
        headers
    }

    fn post_task(&mut self, payload: &Value, key: &str) -> Result<String, String> {
        self.calls.push(Call {
            url: "/api/tasks".to_string(),
            method: "POST".to_string(),
            headers: Self::headers(Some(key)),
            body: payload.clone(),
        });
        match self.queue.pop_front() {
            Some(QueueReply::Reject(message)) => Err(message),
            Some(QueueReply::Ok(id)) => match id {
                Some(value) => Ok(value),
                None => Ok(format!("task-{}", self.calls.len())),
            },
            None => Ok(format!("task-{}", self.calls.len())),
        }
    }

    fn patch_task(&mut self, task_id: &str, payload: &Value) -> Result<(), String> {
        self.calls.push(Call {
            url: format!("/api/tasks/{task_id}"),
            method: "PATCH".to_string(),
            headers: Self::headers(None),
            body: payload.clone(),
        });
        match self.queue.pop_front() {
            Some(QueueReply::Reject(message)) => Err(message),
            _ => Ok(()),
        }
    }

    pub fn plan_edit(
        &self,
        series: &Series,
        key: &str,
        scope: &str,
        changes: &Value,
    ) -> Result<EditPlan, String> {
        let target = match series.occurrences.get(key) {
            Some(record) => record,
            None => return Err("Occurrence not found".to_string()),
        };
        let start_utc = target.original_start_utc.clone();
        let mut entries: Vec<(String, OccurrenceRecord)> = series
            .occurrences
            .iter()
            .map(|(entry_key, record)| (entry_key.clone(), record.clone()))
            .filter(|(entry_key, record)| {
                if scope == "this" {
                    entry_key == key
                } else {
                    record.original_start_utc >= start_utc
                }
            })
            .collect();
        entries.sort_by(|left, right| {
            left.1
                .original_start_utc
                .cmp(&right.1.original_start_utc)
        });
        let mut updates = Vec::new();
        let mut completed = Vec::new();
        for (entry_key, record) in entries {
            if record.status == "completed" || record.status == "done" {
                completed.push(entry_key);
                continue;
            }
            updates.push(EditUpdate {
                key: entry_key,
                task_id: record.task_id,
                payload: changes.clone(),
            });
        }
        Ok(EditPlan {
            updates,
            completed,
            target: key.to_string(),
            scope: scope.to_string(),
        })
    }

    pub fn commit_series_edit(
        &mut self,
        series_id: &str,
        expected_revision: Option<i64>,
        schedule_update: Option<Schedule>,
    ) -> Result<(), String> {
        let mut series = match self.series.get(series_id).cloned() {
            Some(value) => value,
            None => return Err("Series not found".to_string()),
        };
        if let Some(expected) = expected_revision {
            if series.revision != expected {
                return Err(
                    "The series changed in another window. Reopen the task and try again."
                        .to_string(),
                );
            }
        }
        if let Some(schedule) = schedule_update {
            series.schedule = schedule.normalise();
        }
        series.revision += 1;
        self.save_series(series);
        Ok(())
    }

    pub fn apply_edit(
        &mut self,
        series_id: &str,
        expected_revision: Option<i64>,
        key: &str,
        scope: &str,
        changes: &Value,
    ) -> Result<EditResult, String> {
        let series = match self.series.get(series_id).cloned() {
            Some(value) => value,
            None => return Err("Series not found".to_string()),
        };
        let plan = self.plan_edit(&series, key, scope, changes)?;
        self.commit_series_edit(series_id, expected_revision, None)?;
        for update in &plan.updates {
            if let Some(task_id) = &update.task_id {
                self.patch_task(task_id, changes)?;
            }
        }
        Ok(EditResult {
            updated: plan.updates.len(),
            completed: plan.completed,
        })
    }

    fn create_occurrence(
        &mut self,
        series: &Series,
        slot: &Occurrence,
        title: &str,
        assignee: &str,
    ) -> Result<String, String> {
        let key = occurrence_key(&series.id, &slot.original_start_utc);
        if let Some(current) = self.series.get(&series.id) {
            if current.occurrences.contains_key(&key) {
                return Ok("exists".to_string());
            }
        }
        let payload = self.build_task_payload(title, assignee, series, slot);
        let task_id = match self.post_task(&payload, &key) {
            Ok(id) => id,
            Err(message) => return Err(message),
        };
        let mut latest = match self.series.get(&series.id).cloned() {
            Some(value) => value,
            None => series.clone(),
        };
        latest.occurrences.insert(
            key,
            OccurrenceRecord {
                task_id: Some(task_id),
                original_start_utc: slot.original_start_utc.clone(),
                start_utc: Some(slot.start_utc.clone()),
                status: "materialized".to_string(),
            },
        );
        self.save_series(latest);
        Ok("created".to_string())
    }

    pub fn submit_create(
        &mut self,
        options: &SubmitOptions,
    ) -> Result<CreateResult, CreateError> {
        let schedule = options.schedule.normalise();
        let existing = self.series.get(&options.series_id).cloned();
        let mut series = match existing {
            Some(current) => {
                let mut updated = current;
                updated.schedule = schedule;
                if !options.title.is_empty() {
                    updated.title = options.title.clone();
                }
                if !options.assignee.is_empty() {
                    updated.assignee_id = Some(options.assignee.clone());
                }
                updated
            }
            None => {
                let mut created =
                    Series::new(&options.series_id, 1, schedule);
                created.title = options.title.clone();
                if !options.assignee.is_empty() {
                    created.assignee_id = Some(options.assignee.clone());
                }
                created
            }
        };
        for (key, value) in &options.exceptions {
            series.exceptions.insert(key.clone(), value.clone());
        }
        self.save_series(series.clone());
        let slots = self.plan_materialization(
            &series,
            Some(options.from_utc),
            options.horizon_days,
            options.max,
        );
        let mut created = 0usize;
        let mut failed = None;
        for slot in &slots {
            match self.create_occurrence(&series, slot, &options.title, &options.assignee) {
                Ok(outcome) => {
                    if outcome == "created" {
                        created += 1;
                    }
                }
                Err(message) => {
                    failed = Some(message);
                    break;
                }
            }
        }
        let latest = match self.series.get(&options.series_id).cloned() {
            Some(value) => value,
            None => series,
        };
        if let Some(message) = failed {
            return Err(CreateError {
                message,
                created,
                planned: slots.len(),
            });
        }
        Ok(CreateResult {
            created,
            planned: slots.len(),
            series: latest,
        })
    }
}
