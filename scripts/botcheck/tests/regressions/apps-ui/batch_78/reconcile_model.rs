use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Default)]
pub struct Entry {
    pub remote_id: String,
    pub name: String,
    pub status: String,
    pub remote_version: String,
    pub reason: String,
}

impl Entry {
    pub fn new(id: &str, status: &str, revision: &str, reason: &str) -> Self {
        Self {
            remote_id: id.to_string(),
            name: format!("{id}.txt"),
            status: status.to_string(),
            remote_version: if revision.is_empty() {
                "v1".to_string()
            } else {
                revision.to_string()
            },
            reason: reason.to_string(),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct RawJob {
    pub id: String,
    pub provider: String,
    pub direction: String,
    pub account_id: String,
    pub source: String,
    pub destination: String,
    pub status: String,
    pub total: i64,
    pub created_at: String,
    pub updated_at: String,
    pub report: Vec<Entry>,
    pub imported: Option<i64>,
    pub skipped: Option<i64>,
    pub failed: Option<i64>,
}

impl RawJob {
    pub fn new(
        id: &str,
        created_at: &str,
        total: i64,
        report: Vec<Entry>,
        account_id: &str,
        counters: Option<(i64, i64, i64)>,
    ) -> Self {
        Self {
            id: id.to_string(),
            provider: "gdrive".to_string(),
            direction: "import".to_string(),
            account_id: account_id.to_string(),
            source: "folder-1".to_string(),
            destination: "bucket-a/docs".to_string(),
            status: "partial".to_string(),
            total,
            created_at: created_at.to_string(),
            updated_at: created_at.to_string(),
            report,
            imported: counters.map(|value| value.0),
            skipped: counters.map(|value| value.1),
            failed: counters.map(|value| value.2),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Verification {
    pub status: String,
    pub at: BTreeMap<String, String>,
}

#[derive(Clone, Debug)]
pub struct Row {
    pub identity: String,
    pub name: String,
    pub revision: String,
    pub initial_outcome: String,
    pub last_outcome: String,
    pub last_reason: String,
    pub last_attempt: String,
    pub last_attempt_at: String,
    pub attempt_ids: Vec<String>,
    pub last_rank: i64,
    pub is_latest: bool,
    pub verification: String,
    pub verified_at: String,
    pub remaining: String,
}

#[derive(Clone, Debug, Default)]
pub struct Totals {
    pub attempts: usize,
    pub items: i64,
    pub revisions: usize,
    pub imported: i64,
    pub skipped: i64,
    pub unresolved: i64,
    pub missing: i64,
    pub recovered: i64,
    pub verified: i64,
    pub unverified: i64,
}

#[derive(Clone, Debug, Default)]
pub struct Reconciled {
    pub scope: String,
    pub rows: Vec<Row>,
    pub totals: Totals,
    pub verification: String,
}

pub fn jobs_outcome(status: &str) -> String {
    match status.to_lowercase().as_str() {
        "imported" | "created" | "updated" => "imported".to_string(),
        "skipped" => "skipped".to_string(),
        "failed" => "failed".to_string(),
        "conflict" => "conflict".to_string(),
        "planned" => "planned".to_string(),
        _ => "failed".to_string(),
    }
}

pub fn jobs_scope_key(job: &RawJob, fallback_account: &str) -> String {
    let account = if job.account_id.is_empty() {
        fallback_account
    } else {
        job.account_id.as_str()
    };
    let direction = if job.direction.is_empty() {
        "import"
    } else {
        job.direction.as_str()
    };
    [
        job.provider.as_str(),
        direction,
        account,
        job.source.as_str(),
        job.destination.as_str(),
    ]
    .join("|")
}

fn sort_attempts(attempts: &[RawJob]) -> Vec<RawJob> {
    let mut indexed: Vec<(usize, &RawJob)> = attempts.iter().enumerate().collect();
    indexed.sort_by(|(left_index, left), (right_index, right)| {
        let left_at = if !left.created_at.is_empty() {
            left.created_at.as_str()
        } else {
            left.updated_at.as_str()
        };
        let right_at = if !right.created_at.is_empty() {
            right.created_at.as_str()
        } else {
            right.updated_at.as_str()
        };
        if !left_at.is_empty() && !right_at.is_empty() && left_at != right_at {
            return left_at.cmp(right_at);
        }
        if !left_at.is_empty() && right_at.is_empty() {
            return std::cmp::Ordering::Greater;
        }
        if left_at.is_empty() && !right_at.is_empty() {
            return std::cmp::Ordering::Less;
        }
        right_index.cmp(left_index)
    });
    indexed.into_iter().map(|(_, job)| job.clone()).collect()
}

pub fn jobs_attempts(items: &[RawJob], detail: Option<&RawJob>, job: &RawJob) -> Vec<RawJob> {
    if job.id.is_empty() {
        return Vec::new();
    }
    let scope = jobs_scope_key(job, "");
    let mut pool: Vec<RawJob> = Vec::new();
    if let Some(detail) = detail {
        pool.push(detail.clone());
    }
    pool.extend(items.iter().cloned());
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let mut found: Vec<RawJob> = Vec::new();
    for candidate in pool {
        if candidate.id.is_empty() || seen.contains(&candidate.id) {
            continue;
        }
        if jobs_scope_key(&candidate, &job.account_id) != scope {
            continue;
        }
        seen.insert(candidate.id.clone());
        found.push(candidate);
    }
    sort_attempts(&found)
}

fn apply_verification(identity: &str, verification: &Verification) -> (String, String) {
    if verification.status == "ready" {
        if let Some(value) = verification.at.get(identity) {
            return ("verified".to_string(), value.clone());
        }
    }
    if verification.status == "unavailable" {
        return ("unavailable".to_string(), String::new());
    }
    ("unverified".to_string(), String::new())
}

pub fn jobs_reconcile(attempts: &[RawJob], verification: Option<&Verification>) -> Reconciled {
    let idle = Verification {
        status: "idle".to_string(),
        at: BTreeMap::new(),
    };
    let verification = match verification {
        Some(value) => value,
        None => &idle,
    };
    let ordered = sort_attempts(attempts);
    let mut rows: Vec<Row> = Vec::new();
    let mut row_index: BTreeMap<String, usize> = BTreeMap::new();
    let mut denominator: i64 = 0;

    for (attempt_index, attempt) in ordered.iter().enumerate() {
        denominator = denominator.max(attempt.total);
        let job_id = attempt.id.clone();
        let attempt_at = if !attempt.updated_at.is_empty() {
            attempt.updated_at.clone()
        } else {
            attempt.created_at.clone()
        };
        for (entry_index, entry) in attempt.report.iter().enumerate() {
            let identity = if !entry.remote_id.is_empty() {
                entry.remote_id.clone()
            } else {
                entry.name.clone()
            };
            if identity.is_empty() {
                continue;
            }
            let revision = entry.remote_version.clone();
            let row_key = format!("{identity}\u{0}{revision}");
            let outcome = jobs_outcome(&entry.status);
            let rank = attempt_index as i64 * 100000 + entry_index as i64;
            let index = match row_index.get(&row_key) {
                Some(found) => *found,
                None => {
                    let created = Row {
                        identity: identity.clone(),
                        name: if entry.name.is_empty() {
                            identity.clone()
                        } else {
                            entry.name.clone()
                        },
                        revision,
                        initial_outcome: outcome.clone(),
                        last_outcome: outcome.clone(),
                        last_reason: entry.reason.clone(),
                        last_attempt: job_id.clone(),
                        last_attempt_at: attempt_at.clone(),
                        attempt_ids: Vec::new(),
                        last_rank: rank,
                        is_latest: false,
                        verification: "unverified".to_string(),
                        verified_at: String::new(),
                        remaining: "retry".to_string(),
                    };
                    rows.push(created);
                    let at = rows.len() - 1;
                    row_index.insert(row_key.clone(), at);
                    at
                }
            };
            let row = &mut rows[index];
            if !row.attempt_ids.contains(&job_id) {
                row.attempt_ids.push(job_id.clone());
            }
            if rank >= row.last_rank {
                row.last_outcome = outcome;
                row.last_reason = entry.reason.clone();
                row.last_attempt = job_id.clone();
                if !attempt_at.is_empty() {
                    row.last_attempt_at = attempt_at.clone();
                }
                row.last_rank = rank;
            }
        }
    }

    for row in &mut rows {
        let (verification_state, verified_at) =
            apply_verification(&row.identity, verification);
        row.verification = verification_state;
        row.verified_at = verified_at;
    }

    let mut latest_by_identity: BTreeMap<String, usize> = BTreeMap::new();
    let mut identity_order: Vec<String> = Vec::new();
    for (index, row) in rows.iter().enumerate() {
        match latest_by_identity.get(&row.identity) {
            None => {
                latest_by_identity.insert(row.identity.clone(), index);
                identity_order.push(row.identity.clone());
            }
            Some(current) => {
                if row.last_rank >= rows[*current].last_rank {
                    latest_by_identity.insert(row.identity.clone(), index);
                }
            }
        }
    }
    for index in latest_by_identity.values() {
        rows[*index].is_latest = true;
    }
    for row in &mut rows {
        if !row.is_latest {
            row.remaining = "previous".to_string();
        }
    }

    let base = ordered.first();
    let mut base_identities: BTreeSet<String> = BTreeSet::new();
    let mut base_reported = (0i64, 0i64, 0i64);
    if let Some(base) = base {
        for entry in &base.report {
            let identity = if !entry.remote_id.is_empty() {
                entry.remote_id.clone()
            } else {
                entry.name.clone()
            };
            if !identity.is_empty() {
                base_identities.insert(identity);
            }
            match jobs_outcome(&entry.status).as_str() {
                "imported" => base_reported.0 += 1,
                "skipped" => base_reported.1 += 1,
                _ => base_reported.2 += 1,
            }
        }
    }
    let mut residual = match base {
        Some(base) => [
            (match base.imported { Some(v) => v, None => 0 } - base_reported.0).max(0),
            (match base.skipped { Some(v) => v, None => 0 } - base_reported.1).max(0),
            (match base.failed { Some(v) => v, None => 0 } - base_reported.2).max(0),
        ],
        None => [0, 0, 0],
    };
    let mut unseen = identity_order
        .iter()
        .filter(|identity| !base_identities.contains(*identity))
        .count() as i64;
    for bucket in [2usize, 1, 0] {
        let taken = residual[bucket].min(unseen);
        residual[bucket] -= taken;
        unseen -= taken;
    }

    let mut totals = Totals {
        attempts: ordered.len(),
        revisions: rows.len(),
        ..Totals::default()
    };
    for identity in &identity_order {
        let Some(row_index) = latest_by_identity.get(identity) else {
            continue;
        };
        let index = *row_index;
        if (rows[index].initial_outcome == "failed" || rows[index].initial_outcome == "conflict")
            && rows[index].last_outcome == "imported"
        {
            totals.recovered += 1;
        }
        if !rows[index].last_outcome.is_empty() {
            let outcome = rows[index].last_outcome.clone();
            match outcome.as_str() {
                "imported" => {
                    totals.imported += 1;
                    if rows[index].verification == "verified" {
                        totals.verified += 1;
                        rows[index].remaining = "none".to_string();
                    } else {
                        totals.unverified += 1;
                        rows[index].remaining = "verify".to_string();
                    }
                }
                "skipped" => {
                    totals.skipped += 1;
                    rows[index].remaining = "skipped".to_string();
                }
                "conflict" => {
                    totals.unresolved += 1;
                    rows[index].remaining = "conflict".to_string();
                }
                "planned" => {
                    totals.unresolved += 1;
                    rows[index].remaining = "planned".to_string();
                }
                _ => {
                    totals.unresolved += 1;
                    rows[index].remaining = "retry".to_string();
                }
            }
        }
    }
    totals.imported += residual[0];
    totals.skipped += residual[1];
    totals.unresolved += residual[2];
    totals.unverified += residual[0];
    totals.items = identity_order.len() as i64 + residual[0] + residual[1] + residual[2];
    totals.missing = (denominator - totals.items).max(0);

    Reconciled {
        scope: match ordered.first() {
            Some(job) => jobs_scope_key(job, ""),
            None => String::new(),
        },
        rows,
        totals,
        verification: verification.status.clone(),
    }
}
