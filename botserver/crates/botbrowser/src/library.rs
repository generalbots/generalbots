//! Per-scope browser bookmarks, session history and deterministic fixture (#4728).
//!
//! The in-app browser keeps bookmarks and visited pages for the signed-in
//! owner. Records are scoped by the verified identity (user + org + branch),
//! URLs pass the same navigation policy as live browsing, and every mutation
//! is idempotent where it matters:
//!
//! * adding an existing bookmark returns the stored record unchanged;
//! * the sample-branch fixture derives every id from the branch and only
//!   inserts rows that are missing, so reruns never duplicate entries;
//! * history entries are keyed by URL, keeping the newest visit last (or
//!   moving an existing URL to the top) and capped at [`MAX_HISTORY`].

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use chrono::{DateTime, Duration, TimeZone, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::owner::SessionOwner;

/// Stable fixture version returned by the explicit seed action.
pub const FIXTURE_VERSION: &str = "browser-mvp-v1";
/// Dedicated sample branch (mirrors `botsampledata::sample::SAMPLE_BRANCH_ID`).
pub const SAMPLE_BRANCH_ID: Uuid = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0003);
const MAX_BOOKMARKS: usize = 500;
const MAX_HISTORY: usize = 200;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrowserBookmark {
    pub id: Uuid,
    pub url: String,
    pub title: String,
    pub created_at: DateTime<Utc>,
    #[serde(default)]
    pub fixture: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrowserHistoryEntry {
    pub id: Uuid,
    pub url: String,
    pub title: String,
    pub visited_at: DateTime<Utc>,
    #[serde(default)]
    pub fixture: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FixtureSeedReport {
    pub fixture: String,
    pub branch_id: Uuid,
    pub bookmarks_inserted: usize,
    pub history_inserted: usize,
}

pub struct SampleBookmark {
    pub key: &'static str,
    pub url: &'static str,
    pub title: &'static str,
}

pub struct SampleHistory {
    pub key: &'static str,
    pub url: &'static str,
    pub title: &'static str,
    pub minutes_after: i64,
}

/// Deterministic sample bookmarks used by the browser fixture.
pub const SAMPLE_BOOKMARKS: [SampleBookmark; 3] = [
    SampleBookmark {
        key: "example-home",
        url: "https://example.com/",
        title: "Example Domain",
    },
    SampleBookmark {
        key: "example-docs",
        url: "https://example.com/docs",
        title: "Example documentation",
    },
    SampleBookmark {
        key: "rust-home",
        url: "https://www.rust-lang.org/",
        title: "Rust programming language",
    },
];

/// Deterministic sample visits used by the browser fixture.
pub const SAMPLE_HISTORY: [SampleHistory; 4] = [
    SampleHistory {
        key: "example-home",
        url: "https://example.com/",
        title: "Example Domain",
        minutes_after: 0,
    },
    SampleHistory {
        key: "example-docs",
        url: "https://example.com/docs",
        title: "Example documentation",
        minutes_after: 5,
    },
    SampleHistory {
        key: "rust-home",
        url: "https://www.rust-lang.org/",
        title: "Rust programming language",
        minutes_after: 15,
    },
    SampleHistory {
        key: "mdn-html",
        url: "https://developer.mozilla.org/en-US/docs/Web/HTML",
        title: "HTML: HyperText Markup Language",
        minutes_after: 30,
    },
];

/// Deterministic fixture UUID in the same `gb-sample` namespace as the other
/// app packs; includes the branch so two branches never collide.
pub fn fixture_id(branch: Uuid, key: &str) -> Uuid {
    Uuid::new_v5(
        &Uuid::NAMESPACE_OID,
        format!("gb-sample:{branch}:browser:{key}").as_bytes(),
    )
}

fn fixture_time(minutes_after: i64) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 1, 9, 0, 0)
        .single()
        .map(|base| base + Duration::minutes(minutes_after))
        .unwrap_or(DateTime::UNIX_EPOCH)
}

fn validate_url(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("URL is required".to_string());
    }
    match crate::url_policy::validate_navigation_url(trimmed) {
        Ok(_) => Ok(trimmed.to_string()),
        Err(_) => Err("URL rejected by policy".to_string()),
    }
}

fn default_title(url: &str) -> String {
    match url::Url::parse(url) {
        Ok(parsed) => {
            let tail = parsed
                .path_segments()
                .and_then(|segments| {
                    segments
                        .filter(|part| !part.is_empty())
                        .last()
                        .map(str::to_string)
                });
            match tail {
                Some(segment) => segment,
                None => parsed
                    .host_str()
                    .map(str::to_string)
                    .unwrap_or_else(|| url.to_string()),
            }
        }
        Err(_) => url.to_string(),
    }
}

fn normalize_title(title: Option<&str>, url: &str) -> String {
    match title.map(str::trim).filter(|value| !value.is_empty()) {
        Some(value) => value.chars().take(200).collect(),
        None => default_title(url).chars().take(200).collect(),
    }
}

#[derive(Debug, Default)]
pub struct BrowserLibrary {
    pub bookmarks: Vec<BrowserBookmark>,
    pub history: Vec<BrowserHistoryEntry>,
}

impl BrowserLibrary {
    pub fn list_bookmarks(&self) -> Vec<BrowserBookmark> {
        self.bookmarks.clone()
    }

    /// Adds a bookmark idempotently: a repeated URL returns the existing row
    /// instead of creating a duplicate.
    pub fn add_bookmark(
        &mut self,
        url: &str,
        title: Option<&str>,
        now: DateTime<Utc>,
    ) -> Result<(BrowserBookmark, bool), String> {
        let url = validate_url(url)?;
        if let Some(existing) = self.bookmarks.iter().find(|item| item.url == url) {
            return Ok((existing.clone(), false));
        }
        if self.bookmarks.len() >= MAX_BOOKMARKS {
            return Err("bookmark limit reached".to_string());
        }
        let title = normalize_title(title, &url);
        let bookmark = BrowserBookmark {
            id: Uuid::new_v4(),
            url,
            title,
            created_at: now,
            fixture: false,
        };
        self.bookmarks.insert(0, bookmark.clone());
        Ok((bookmark, true))
    }

    pub fn remove_bookmark(&mut self, id: Uuid) -> bool {
        let before = self.bookmarks.len();
        self.bookmarks.retain(|item| item.id != id);
        self.bookmarks.len() != before
    }

    pub fn remove_bookmark_url(&mut self, url: &str) -> bool {
        let before = self.bookmarks.len();
        self.bookmarks.retain(|item| item.url != url.trim());
        self.bookmarks.len() != before
    }

    pub fn list_history(&self) -> Vec<BrowserHistoryEntry> {
        self.history.clone()
    }

    /// Records a visit. Visiting the same URL again refreshes its title and
    /// timestamp in place instead of growing duplicate rows.
    pub fn record_visit(
        &mut self,
        url: &str,
        title: Option<&str>,
        now: DateTime<Utc>,
    ) -> Result<(BrowserHistoryEntry, bool), String> {
        let url = validate_url(url)?;
        if let Some(existing) = self.history.iter_mut().find(|item| item.url == url) {
            existing.title = normalize_title(title, &url);
            existing.visited_at = now;
            return Ok((existing.clone(), false));
        }
        let entry = BrowserHistoryEntry {
            id: Uuid::new_v4(),
            url: url.clone(),
            title: normalize_title(title, &url),
            visited_at: now,
            fixture: false,
        };
        self.history.insert(0, entry.clone());
        self.history.truncate(MAX_HISTORY);
        Ok((entry, true))
    }

    pub fn remove_history(&mut self, id: Uuid) -> bool {
        let before = self.history.len();
        self.history.retain(|item| item.id != id);
        self.history.len() != before
    }

    pub fn clear_history(&mut self) -> usize {
        let removed = self.history.len();
        self.history.clear();
        removed
    }

    /// Seeds the branch-scoped sample fixture. Deterministic ids and a
    /// contains-check make repeated calls idempotent while keeping any
    /// user-added or edited bookmarks untouched.
    pub fn seed_fixture(&mut self, branch: Uuid) -> FixtureSeedReport {
        let mut bookmarks_inserted = 0usize;
        for sample in &SAMPLE_BOOKMARKS {
            let id = fixture_id(branch, &format!("bookmark:{}", sample.key));
            if self.bookmarks.iter().any(|item| item.id == id) {
                continue;
            }
            if self.bookmarks.iter().any(|item| item.url == sample.url) {
                continue;
            }
            self.bookmarks.push(BrowserBookmark {
                id,
                url: sample.url.to_string(),
                title: sample.title.to_string(),
                created_at: fixture_time(0),
                fixture: true,
            });
            bookmarks_inserted += 1;
        }
        let mut history_inserted = 0usize;
        for sample in &SAMPLE_HISTORY {
            let id = fixture_id(branch, &format!("history:{}", sample.key));
            if self.history.iter().any(|item| item.id == id) {
                continue;
            }
            if self.history.iter().any(|item| item.url == sample.url) {
                continue;
            }
            self.history.push(BrowserHistoryEntry {
                id,
                url: sample.url.to_string(),
                title: sample.title.to_string(),
                visited_at: fixture_time(sample.minutes_after),
                fixture: true,
            });
            history_inserted += 1;
        }
        self.history
            .sort_by(|left, right| right.visited_at.cmp(&left.visited_at));
        FixtureSeedReport {
            fixture: FIXTURE_VERSION.to_string(),
            branch_id: branch,
            bookmarks_inserted,
            history_inserted,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct LibraryScope {
    user_id: Uuid,
    org_id: Option<Uuid>,
    branch_id: Option<Uuid>,
}

impl From<&SessionOwner> for LibraryScope {
    fn from(owner: &SessionOwner) -> Self {
        Self {
            user_id: owner.owner_user_id,
            org_id: owner.org_id,
            branch_id: owner.branch_id,
        }
    }
}

type SharedStore = Mutex<HashMap<LibraryScope, BrowserLibrary>>;

fn store() -> &'static SharedStore {
    static STORE: OnceLock<SharedStore> = OnceLock::new();
    STORE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn with_library<R>(owner: &SessionOwner, action: impl FnOnce(&mut BrowserLibrary) -> R) -> R {
    let scope = LibraryScope::from(owner);
    let mut guard = match store().lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    let library = guard.entry(scope).or_default();
    action(library)
}

fn with_sample_library<R>(
    owner: &SessionOwner,
    action: impl FnOnce(&mut BrowserLibrary) -> R,
) -> R {
    with_library(owner, |library| {
        if owner.branch_id == Some(SAMPLE_BRANCH_ID) {
            let _ = library.seed_fixture(SAMPLE_BRANCH_ID);
        }
        action(library)
    })
}

pub fn list_bookmarks_for(owner: &SessionOwner) -> Vec<BrowserBookmark> {
    with_sample_library(owner, |library| library.list_bookmarks())
}

pub fn add_bookmark_for(
    owner: &SessionOwner,
    url: &str,
    title: Option<&str>,
    now: DateTime<Utc>,
) -> Result<(BrowserBookmark, bool), String> {
    with_library(owner, |library| library.add_bookmark(url, title, now))
}

pub fn remove_bookmark_for(owner: &SessionOwner, id: Uuid) -> bool {
    with_library(owner, |library| library.remove_bookmark(id))
}

pub fn list_history_for(owner: &SessionOwner) -> Vec<BrowserHistoryEntry> {
    with_sample_library(owner, |library| library.list_history())
}

pub fn record_visit_for(
    owner: &SessionOwner,
    url: &str,
    title: Option<&str>,
    now: DateTime<Utc>,
) -> Result<(BrowserHistoryEntry, bool), String> {
    with_library(owner, |library| library.record_visit(url, title, now))
}

pub fn remove_history_for(owner: &SessionOwner, id: Uuid) -> bool {
    with_library(owner, |library| library.remove_history(id))
}

pub fn clear_history_for(owner: &SessionOwner) -> usize {
    with_library(owner, BrowserLibrary::clear_history)
}

/// Seeds the fixture for the caller's branch (or the dedicated sample branch
/// when the caller has no branch claim). Returns the report and resulting
/// library so the client can merge the deterministic entries.
pub fn seed_fixture_for(
    owner: &SessionOwner,
) -> (
    FixtureSeedReport,
    Vec<BrowserBookmark>,
    Vec<BrowserHistoryEntry>,
) {
    let branch = owner.branch_id.unwrap_or(SAMPLE_BRANCH_ID);
    let report = with_library(owner, |library| library.seed_fixture(branch));
    let (bookmarks, history) = with_library(owner, |library| {
        (library.list_bookmarks(), library.list_history())
    });
    (report, bookmarks, history)
}

#[cfg(test)]
#[path = "library_tests.rs"]
mod tests;
