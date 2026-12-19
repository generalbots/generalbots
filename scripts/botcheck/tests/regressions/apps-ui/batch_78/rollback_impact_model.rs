use std::collections::BTreeMap;

pub const FRESH_MS: i64 = 5 * 60000;

#[derive(Clone, Debug, Default)]
pub struct ReviewGroup {
    pub owner: Option<String>,
    pub state: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Review {
    pub owner: Option<String>,
    pub state: Option<String>,
    pub groups: BTreeMap<String, ReviewGroup>,
}

#[derive(Clone, Debug, Default)]
pub struct Impact {
    pub coverage: String,
    pub surfaces: Vec<String>,
    pub counts: Option<BTreeMap<String, i64>>,
    pub review: Option<Review>,
    pub cutover_revision: Option<String>,
    pub observation_id: Option<String>,
    pub assessed_at_ms: Option<i64>,
}

impl Impact {
    pub fn complete(now: i64) -> Self {
        let mut counts = BTreeMap::new();
        counts.insert("destination_only".to_string(), 2);
        counts.insert("source_only".to_string(), 0);
        counts.insert("conflicts".to_string(), 3);
        counts.insert("unchanged".to_string(), 4);
        let mut groups = BTreeMap::new();
        groups.insert(
            "destination_only".to_string(),
            ReviewGroup {
                owner: Some("files-owner@example.com".to_string()),
                state: Some("in_progress".to_string()),
            },
        );
        groups.insert(
            "conflicts".to_string(),
            ReviewGroup {
                owner: Some("data-steward@example.com".to_string()),
                state: Some("open".to_string()),
            },
        );
        Self {
            coverage: "complete".to_string(),
            surfaces: vec!["mail".to_string(), "files".to_string()],
            counts: Some(counts),
            review: Some(Review {
                owner: Some("ops@example.com".to_string()),
                state: Some("open".to_string()),
                groups,
            }),
            cutover_revision: Some("rev-1".to_string()),
            observation_id: Some("00000000-0000-4000-8000-000000000117".to_string()),
            assessed_at_ms: Some(now - 60000),
        }
    }
}

#[derive(Clone, Debug)]
pub struct AssessOptions {
    pub now: i64,
    pub current_revision: Option<String>,
    pub stale: bool,
}

#[derive(Clone, Debug)]
pub struct Group {
    pub id: String,
    pub count: i64,
    pub unresolved: bool,
    pub owner: String,
    pub review: String,
}

#[derive(Clone, Debug)]
pub struct Model {
    pub status: String,
    pub complete: bool,
    pub obsolete: bool,
    pub fresh: bool,
    pub total: Option<i64>,
    pub groups: Vec<Group>,
    pub surfaces: Vec<String>,
    pub unknown_owner: String,
    pub unknown_review: String,
}

fn has_count(counts: &BTreeMap<String, i64>, id: &str) -> bool {
    match counts.get(id) {
        Some(value) => *value >= 0,
        None => false,
    }
}

fn review_state(name: &str) -> String {
    if name == "open" || name == "in_progress" || name == "resolved" {
        name.to_string()
    } else {
        "open".to_string()
    }
}

pub fn assess(impact: &Impact, options: &AssessOptions) -> Model {
    let counts = impact.counts.as_ref();
    let complete = impact.coverage == "complete"
        && match counts {
            Some(map) => ["destination_only", "source_only", "conflicts", "unchanged"]
                .iter()
                .all(|id| has_count(map, id)),
            None => false,
        };
    let review = match impact.review.clone() {
        Some(value) => value,
        None => Review::default(),
    };
    let owner_of = |id: &str| -> String {
        let entry = review.groups.get(id);
        let entry_owner = match entry.and_then(|group| group.owner.as_deref()) {
            Some(value) if !value.trim().is_empty() => Some(value.trim().to_string()),
            _ => None,
        };
        match entry_owner {
            Some(value) => value,
            None => match review.owner.as_deref() {
                Some(value) if !value.trim().is_empty() => value.trim().to_string(),
                _ => String::new(),
            },
        }
    };
    let review_of = |id: &str| -> String {
        let group_state = review
            .groups
            .get(id)
            .and_then(|group| group.state.as_deref());
        let state = match group_state {
            Some(value) => value,
            None => match review.state.as_deref() {
                Some(value) => value,
                None => "open",
            },
        };
        review_state(state)
    };
    let surfaces: Vec<String> = impact
        .surfaces
        .iter()
        .filter(|name| !name.trim().is_empty())
        .cloned()
        .collect();
    let fresh = match impact.assessed_at_ms {
        Some(assessed) => {
            let age = options.now - assessed;
            (0..=FRESH_MS).contains(&age)
        }
        None => false,
    };
    let revision_changed = match (&impact.cutover_revision, &options.current_revision) {
        (Some(left), Some(right)) => !left.is_empty() && !right.is_empty() && left != right,
        _ => false,
    };
    let obsolete = options.stale || revision_changed;

    let definition = [
        ("destination_only", true),
        ("conflicts", true),
        ("source_only", false),
        ("unchanged", false),
    ];
    let mut groups = Vec::new();
    let mut total: i64 = 0;
    if complete {
        if let Some(map) = counts {
            for (id, unresolved_flag) in definition {
                let count = match map.get(id) {
                    Some(value) => *value,
                    None => 0,
                };
                let unresolved = unresolved_flag && count > 0;
                groups.push(Group {
                    id: id.to_string(),
                    count,
                    unresolved,
                    owner: if unresolved { owner_of(id) } else { String::new() },
                    review: if unresolved { review_of(id) } else { String::new() },
                });
                total += count;
            }
        }
    }
    let status = if complete {
        "complete".to_string()
    } else if impact.coverage == "partial"
        || impact.coverage == "complete"
        || counts.is_some()
    {
        "partial".to_string()
    } else {
        "unknown".to_string()
    };
    Model {
        status,
        complete,
        obsolete,
        fresh,
        total: if complete { Some(total) } else { None },
        groups,
        surfaces,
        unknown_owner: if complete {
            String::new()
        } else {
            owner_of("unknown")
        },
        unknown_review: if complete {
            String::new()
        } else {
            review_of("unknown")
        },
    }
}

