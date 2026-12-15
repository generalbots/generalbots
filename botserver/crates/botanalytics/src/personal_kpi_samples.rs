use chrono::{DateTime, Days, NaiveDate, TimeDelta, TimeZone, Utc};
use chrono_tz::Tz;
use diesel::prelude::*;
use diesel::sql_types::{BigInt, Date, Nullable, Text, Timestamptz, Uuid as SqlUuid};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::personal_kpis::Scope;

const TOTAL: &str = "tickets.total";
const RESOLVED: &str = "tickets.resolved";
const AI_ORIGIN: &str = "tickets.ai_origin";

#[derive(Clone, Deserialize, PartialEq, Serialize)]
pub(super) struct SampleInput {
    pub numerator: String,
    pub denominator: String,
    pub team_id: Option<Uuid>,
    pub days: u64,
    pub timezone: String,
}

impl SampleInput {
    pub(super) fn compatible(&self) -> bool {
        self.denominator == TOTAL && matches!(self.numerator.as_str(), RESOLVED | AI_ORIGIN)
    }

    pub(super) fn valid_period(&self) -> bool {
        matches!(self.days, 7 | 14 | 30) && self.timezone.parse::<Tz>().is_ok()
    }
}

#[derive(Serialize, QueryableByName)]
pub(super) struct Team {
    #[diesel(sql_type = SqlUuid)]
    pub id: Uuid,
    #[diesel(sql_type = Text)]
    pub name: String,
}

pub(super) fn teams(conn: &mut PgConnection, scope: Scope) -> QueryResult<Vec<Team>> {
    diesel::sql_query(
        "SELECT id, name FROM people_teams
         WHERE org_id = $1 AND branch_id = $2 AND is_active ORDER BY name, id",
    )
    .bind::<SqlUuid, _>(scope.org)
    .bind::<SqlUuid, _>(scope.branch)
    .load(conn)
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case", tag = "status")]
pub(super) enum Sample {
    Ready(Counts),
    ZeroDenominator(Counts),
    Incompatible,
    InvalidPeriod,
    MissingTeam,
    SourceUnavailable,
}

#[derive(Serialize)]
pub(super) struct Counts {
    from: NaiveDate,
    until: NaiveDate,
    sampled_at: DateTime<Utc>,
    latest_update: Option<DateTime<Utc>>,
    numerator: i64,
    denominator: i64,
    value: Option<f64>,
    days: Vec<DayCount>,
}

#[derive(QueryableByName, Serialize)]
struct DayCount {
    #[diesel(sql_type = Date)]
    date: NaiveDate,
    #[diesel(sql_type = BigInt)]
    numerator: i64,
    #[diesel(sql_type = BigInt)]
    denominator: i64,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    latest_update: Option<DateTime<Utc>>,
}

struct Period {
    from: NaiveDate,
    until: NaiveDate,
    from_utc: DateTime<Utc>,
    until_utc: DateTime<Utc>,
}

fn start_of_day(timezone: Tz, day: NaiveDate) -> Option<DateTime<Utc>> {
    let midnight = day.and_hms_opt(0, 0, 0)?;
    // A time zone can change offset at midnight or even skip a whole date.
    (0..=1440).find_map(|minutes| {
        let local = midnight.checked_add_signed(TimeDelta::minutes(minutes))?;
        timezone.from_local_datetime(&local).earliest().map(|time| time.to_utc())
    })
}

fn period(input: &SampleInput, now: DateTime<Utc>) -> Option<Period> {
    if !input.valid_period() {
        return None;
    }
    let timezone = input.timezone.parse::<Tz>().ok()?;
    let until = now.with_timezone(&timezone).date_naive();
    let from = until.checked_sub_days(Days::new(input.days))?;
    Some(Period {
        from,
        until,
        from_utc: start_of_day(timezone, from)?,
        until_utc: start_of_day(timezone, until)?,
    })
}

fn summarize(period: Period, sampled_at: DateTime<Utc>, days: Vec<DayCount>) -> Sample {
    let numerator = days.iter().map(|day| day.numerator).sum::<i64>();
    let denominator = days.iter().map(|day| day.denominator).sum::<i64>();
    let latest_update = days.iter().filter_map(|day| day.latest_update).max();
    let value = (denominator > 0).then(|| numerator as f64 / denominator as f64);
    let counts = Counts {
        from: period.from,
        until: period.until,
        sampled_at,
        latest_update,
        numerator,
        denominator,
        value,
        days,
    };
    if value.is_some() { Sample::Ready(counts) } else { Sample::ZeroDenominator(counts) }
}

pub(super) fn sample(
    conn: &mut PgConnection,
    scope: Scope,
    available_teams: Option<&[Team]>,
    input: &SampleInput,
    now: DateTime<Utc>,
) -> Sample {
    if !input.compatible() {
        return Sample::Incompatible;
    }
    let Some(period) = period(input, now) else {
        return Sample::InvalidPeriod;
    };
    if let Some(team_id) = input.team_id {
        let Some(teams) = available_teams else {
            return Sample::SourceUnavailable;
        };
        if !teams.iter().any(|team| team.id == team_id) {
            return Sample::MissingTeam;
        }
    }
    // The numerator is a subset of the same cohort used for the denominator.
    // Stable metric IDs choose fixed predicates. The filter and period are bound.
    let rows = diesel::sql_query(
        "SELECT (created_at AT TIME ZONE $5)::date AS date,
                COUNT(*) FILTER (WHERE CASE $6
                    WHEN 'tickets.resolved' THEN status IN ('resolved', 'closed')
                    WHEN 'tickets.ai_origin' THEN source = 'ai'
                    ELSE FALSE END)::bigint AS numerator,
                COUNT(*)::bigint AS denominator, MAX(updated_at) AS latest_update
         FROM support_tickets
         WHERE org_id = $1 AND branch_id = $2 AND created_at >= $3 AND created_at < $4
           AND ($7 IS NULL OR team_id = $7)
         GROUP BY 1 ORDER BY 1",
    )
    .bind::<SqlUuid, _>(scope.org)
    .bind::<SqlUuid, _>(scope.branch)
    .bind::<Timestamptz, _>(period.from_utc)
    .bind::<Timestamptz, _>(period.until_utc)
    .bind::<Text, _>(&input.timezone)
    .bind::<Text, _>(&input.numerator)
    .bind::<Nullable<SqlUuid>, _>(input.team_id)
    .load::<DayCount>(conn);
    match rows {
        Ok(days) => summarize(period, Utc::now(), days),
        Err(error) => {
            log::warn!("could not load personal KPI sample: {error}");
            Sample::SourceUnavailable
        }
    }
}

#[cfg(test)]
#[path = "personal_kpi_samples_tests.rs"]
mod tests;
