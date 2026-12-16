use regex::Regex;
use serde::Deserialize;
use std::collections::BTreeMap;
use url::Url;

const ACCESSIBILITY_FLOOR: i32 = 95;
const PERFORMANCE_FLOOR: i32 = 20;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Report {
    final_url: String,
    categories: Categories,
    audits: BTreeMap<String, Audit>,
}

#[derive(Deserialize)]
struct Categories {
    accessibility: Option<Category>,
    performance: Option<Category>,
}

#[derive(Deserialize)]
struct Category {
    score: Option<f64>,
}

impl Category {
    fn percent(category: Option<&Self>) -> i32 {
        let score = category
            .and_then(|category| category.score)
            .unwrap_or_default();
        (score * 100.0).round() as i32
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Audit {
    id: String,
    title: String,
    score: Option<f64>,
    score_display_mode: String,
}

impl Audit {
    fn is_serious(&self) -> bool {
        self.score.is_some_and(|score| score < 1.0)
            && self.score_display_mode == "binary"
            && self.id != "bf-cache"
    }
}

impl Report {
    pub(super) fn final_url(&self) -> Result<Url, String> {
        Url::parse(&self.final_url)
            .map_err(|error| format!("invalid finalUrl in Lighthouse report: {error}"))
    }

    pub(super) fn evaluate(
        &self,
        requested: &Url,
        final_url: &Url,
        require_desktop: bool,
        main_landmarks: Option<usize>,
    ) -> Outcome<'_> {
        let accessibility = Category::percent(self.categories.accessibility.as_ref());
        let performance = Category::percent(self.categories.performance.as_ref());
        let serious: Vec<_> = self
            .audits
            .values()
            .filter(|audit| audit.is_serious())
            .collect();
        let mut failures = Vec::new();
        if accessibility < ACCESSIBILITY_FLOOR {
            failures.push(format!(
                "accessibility {accessibility} is below the {ACCESSIBILITY_FLOOR} floor"
            ));
        }
        if performance < PERFORMANCE_FLOOR {
            failures.push(format!(
                "performance {performance} is below the {PERFORMANCE_FLOOR} smoke floor"
            ));
        }
        if !serious.is_empty() {
            failures.push(format!(
                "{} binary accessibility audit(s) failed",
                serious.len()
            ));
        }
        let requested_path = path_for_comparison(requested);
        if require_desktop && path_for_comparison(final_url) != requested_path {
            failures.push(format!(
                "refusing to certify {requested_path}: the audit redirected to {}",
                self.final_url
            ));
        }
        if main_landmarks == Some(0) {
            failures.push("no <main> or [role=main] landmark in the rendered page".to_owned());
        }
        Outcome {
            accessibility,
            performance,
            serious,
            main_landmarks,
            final_url: &self.final_url,
            failures,
        }
    }
}

fn path_for_comparison(url: &Url) -> &str {
    url.path().strip_suffix('/').unwrap_or(url.path())
}

pub(super) struct Outcome<'a> {
    accessibility: i32,
    performance: i32,
    serious: Vec<&'a Audit>,
    main_landmarks: Option<usize>,
    final_url: &'a str,
    pub(super) failures: Vec<String>,
}

impl Outcome<'_> {
    pub(super) fn passed(&self) -> bool {
        self.failures.is_empty()
    }

    pub(super) fn print(&self) {
        let landmarks = self
            .main_landmarks
            .map_or_else(|| "-1".to_owned(), |count| count.to_string());
        println!(
            "accessibility={} performance={} main-landmarks={landmarks} final={}",
            self.accessibility, self.performance, self.final_url
        );
        for audit in &self.serious {
            println!(" - {}: {}", audit.id, audit.title);
        }
        for failure in &self.failures {
            eprintln!("{failure}");
        }
        if self.main_landmarks.is_none() {
            eprintln!("could not render the page to verify a main landmark");
        }
    }
}

// Lighthouse's landmark-one-main can be satisfied by the wrong tree (#1791).
// Repeat the original gate's check on the DOM after the boot scripts run.
pub(super) fn count_main_landmarks(dom: &str) -> Result<usize, regex::Error> {
    let main = Regex::new(r"(?i-u:<main\b)")?;
    let role = Regex::new(r#"(?i)<[^>]+(?-u:\b)role=["']main["'][^>]*>"#)?;
    let role_only = role.find_iter(dom).filter(|tag| {
        !main
            .find(tag.as_str())
            .is_some_and(|found| found.start() == 0)
    });
    Ok(main.find_iter(dom).count() + role_only.count())
}
