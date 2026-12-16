use crate::support::{civil_from_days, date_from_day, days_from_civil};

#[derive(Clone, Copy, Debug)]
pub struct Utc {
    pub day: i64,
    pub minute_of_day: u32,
}

impl Utc {
    pub fn new(year: i64, month_zero: u32, day: u32, hour: u32, minute: u32) -> Self {
        Self {
            day: days_from_civil(year, month_zero + 1, day),
            minute_of_day: hour * 60 + minute,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct ReviewSettings {
    pub time_zone: Option<String>,
    pub start_month: Option<i64>,
    pub months_per_period: Option<i64>,
    pub label: Option<String>,
    pub name: Option<String>,
}

impl ReviewSettings {
    pub fn utc() -> Self {
        Self {
            time_zone: Some("UTC".to_string()),
            ..Self::default()
        }
    }

    pub fn zone(zone: &str) -> Self {
        Self {
            time_zone: Some(zone.to_string()),
            ..Self::default()
        }
    }

    pub fn fiscal(
        start_month: i64,
        months_per_period: i64,
        label: &str,
    ) -> Self {
        Self {
            time_zone: Some("UTC".to_string()),
            start_month: Some(start_month),
            months_per_period: Some(months_per_period),
            label: Some(label.to_string()),
            name: None,
        }
    }

    pub fn named(name: &str) -> Self {
        Self {
            time_zone: Some("UTC".to_string()),
            name: Some(name.to_string()),
            ..Self::default()
        }
    }
}

#[derive(Clone, Debug)]
pub struct Draft {
    pub name: String,
    pub start_date: String,
    pub end_date: String,
    pub quarter: i64,
    pub year: i64,
}

#[derive(Clone, Debug)]
pub struct Prompt {
    pub message: String,
    pub value: String,
    pub start_date: String,
    pub end_date: String,
}

#[derive(Clone, Debug)]
pub struct HrRequest {
    pub url: String,
    pub method: String,
    pub name: String,
    pub start_date: String,
    pub end_date: String,
}

#[derive(Clone, Debug)]
pub struct Feedback {
    pub message: String,
    pub kind: String,
}

fn local_date(instant: Utc, zone: Option<&str>) -> (i64, i64, u32) {
    let offset_minutes: i64 = match zone {
        Some("America/Sao_Paulo") => -180,
        Some("Asia/Tokyo") => 540,
        _ => 0,
    };
    let total = instant.day * 1440 + instant.minute_of_day as i64 + offset_minutes;
    let local_day = total.div_euclid(1440);
    let (year, month, _day) = civil_from_days(local_day);
    (local_day, year, month)
}

fn catalog_value(locale: &str, key: &str) -> Option<&'static str> {
    match (locale, key) {
        ("pt-BR", "hr-review-suggestion") => Some("Revisão {quarter} {year}"),
        ("pt-BR", "hr-review-quarter-label") => Some("T{number}"),
        ("pt-BR", "hr-review-cycle-name-prompt") => Some("Nome do ciclo de avaliação:"),
        ("pt-BR", "hr-review-started") => Some("Ciclo de avaliação iniciado"),
        ("pt-BR", "hr-review-start-failed") => Some("Falha ao iniciar o ciclo de avaliação"),
        (_, "hr-review-suggestion") => Some("{quarter} {year} review"),
        (_, "hr-review-quarter-label") => Some("Q{number}"),
        (_, "hr-review-cycle-name-prompt") => Some("Review cycle name:"),
        (_, "hr-review-started") => Some("Review cycle started"),
        (_, "hr-review-start-failed") => Some("Failed to start review"),
        _ => None,
    }
}

pub struct HrModel {
    pub locale: String,
    pub saved_zone: Option<String>,
    pub cycle_settings: ReviewSettings,
    pub translation_keys: Vec<String>,
    pub requests: Vec<HrRequest>,
    pub prompts: Vec<Prompt>,
    pub feedback: Vec<Feedback>,
    pub performance_reloads: usize,
    pub stats_reloads: usize,
    fail_next_fetch: bool,
    now_override: Option<Utc>,
}

impl HrModel {
    pub fn new(locale: &str, saved_zone: Option<&str>) -> Self {
        Self {
            locale: locale.to_string(),
            saved_zone: saved_zone.map(|value| value.to_string()),
            cycle_settings: ReviewSettings::default(),
            translation_keys: Vec::new(),
            requests: Vec::new(),
            prompts: Vec::new(),
            feedback: Vec::new(),
            performance_reloads: 0,
            stats_reloads: 0,
            fail_next_fetch: false,
            now_override: None,
        }
    }

    fn text(&mut self, key: &str, fallback: &str, params: &[(&str, String)]) -> String {
        self.translation_keys.push(key.to_string());
        let mut text = match catalog_value(&self.locale, key) {
            Some(value) => value.to_string(),
            None => fallback.to_string(),
        };
        for (name, value) in params {
            text = text.replace(&format!("{{{name}}}"), value);
        }
        text
    }

    pub fn set_locale(&mut self, locale: &str) {
        self.locale = locale.to_string();
    }

    pub fn fail_next_fetch(&mut self) {
        self.fail_next_fetch = true;
    }

    pub fn draft(&mut self, instant: Utc) -> Draft {
        let settings = self.cycle_settings.clone();
        let zone = match settings.time_zone.as_ref() {
            Some(value) if !value.is_empty() => Some(value.clone()),
            _ => self.saved_zone.clone(),
        };
        let (_day, local_year, local_month) = local_date(instant, zone.as_deref());
        let start_month = match settings.start_month {
            Some(value) if (1..=12).contains(&value) => value - 1,
            _ => 0,
        };
        let allowed = [1_i64, 2, 3, 4, 6, 12];
        let months_per_period = match settings.months_per_period {
            Some(value) if allowed.contains(&value) => value,
            _ => 3,
        };
        let month_index = local_month as i64 - 1;
        let period = (month_index - start_month + 12).rem_euclid(12) / months_per_period + 1;
        let fiscal_year = if month_index < start_month {
            local_year - 1
        } else {
            local_year
        };
        let mut period_year = fiscal_year;
        let mut period_month = start_month + (period - 1) * months_per_period;
        if period_month >= 12 {
            period_month -= 12;
            period_year += 1;
        }
        let start_total = period_year * 12 + period_month;
        let start_day = days_from_civil(
            start_total.div_euclid(12),
            (start_total.rem_euclid(12) + 1) as u32,
            1,
        );
        let next_total = start_total + months_per_period;
        let next_day = days_from_civil(
            next_total.div_euclid(12),
            (next_total.rem_euclid(12) + 1) as u32,
            1,
        );
        let start_date = date_from_day(start_day);
        let end_date = date_from_day(next_day - 1);
        let name = match &settings.name {
            Some(value) if !value.trim().is_empty() => value.trim().to_string(),
            _ => match &settings.label {
                Some(value) if !value.trim().is_empty() => value
                    .trim()
                    .replace("{period}", &period.to_string())
                    .replace("{quarter}", &period.to_string())
                    .replace("{year}", &fiscal_year.to_string()),
                _ => {
                    let quarter_label = self.text(
                        "hr-review-quarter-label",
                        "Q{number}",
                        &[("number", period.to_string())],
                    );
                    self.text(
                        "hr-review-suggestion",
                        "{quarter} {year} review",
                        &[
                            ("quarter", quarter_label),
                            ("year", fiscal_year.to_string()),
                        ],
                    )
                }
            },
        };
        Draft {
            name,
            start_date,
            end_date,
            quarter: period,
            year: fiscal_year,
        }
    }

    pub fn start_review(&mut self) {
        let instant = match self.now_override {
            Some(value) => value,
            None => Utc::new(2026, 0, 1, 0, 0),
        };
        let draft = self.draft(instant);
        let label = self.text("hr-review-cycle-name-prompt", "Review cycle name:", &[]);
        self.prompts.push(Prompt {
            message: label,
            value: draft.name,
            start_date: draft.start_date,
            end_date: draft.end_date,
        });
    }

    pub fn suggest(&mut self, instant: Utc, settings: Option<ReviewSettings>) -> Prompt {
        self.prompts.clear();
        self.cycle_settings = settings.unwrap_or_default();
        self.now_override = Some(instant);
        self.start_review();
        match self.prompts.last() {
            Some(prompt) => prompt.clone(),
            None => Prompt {
                message: String::new(),
                value: String::new(),
                start_date: String::new(),
                end_date: String::new(),
            },
        }
    }

    pub fn review_cycle_draft(&mut self, instant: Utc) -> Draft {
        self.draft(instant)
    }

    pub fn on_ok(&mut self, prompt: &Prompt, name: Option<&str>) {
        let cycle_name = match name {
            Some(value) => value.trim(),
            None => "",
        };
        if cycle_name.is_empty() {
            return;
        }
        if self.fail_next_fetch {
            self.fail_next_fetch = false;
            let message = self.text("hr-review-start-failed", "Failed to start review", &[]);
            self.feedback.push(Feedback {
                message,
                kind: "error".to_string(),
            });
            return;
        }
        self.requests.push(HrRequest {
            url: "/api/hr/review-cycles".to_string(),
            method: "POST".to_string(),
            name: cycle_name.to_string(),
            start_date: prompt.start_date.clone(),
            end_date: prompt.end_date.clone(),
        });
        self.performance_reloads += 1;
        self.stats_reloads += 1;
        let message = self.text("hr-review-started", "Review cycle started", &[]);
        self.feedback.push(Feedback {
            message,
            kind: "success".to_string(),
        });
    }
}
