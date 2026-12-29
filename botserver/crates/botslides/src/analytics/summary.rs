//! #4853 — server-side aggregation over deduped Slides measurement events.

use chrono::{DateTime, Utc};
use diesel::prelude::*;
use diesel::sql_types::{BigInt, Integer, Nullable, Text, Timestamptz};
use serde_json::{json, Value};

use super::counts::{
    summarize_slide_counts, CountStatus, SlideCountInput, SlideCountRow,
};
use super::config::{measurement_config, MeasurementConfig};

#[derive(QueryableByName)]
struct TotalsRow {
    #[diesel(sql_type = BigInt)]
    opens: i64,
    #[diesel(sql_type = BigInt)]
    sessions: i64,
    #[diesel(sql_type = BigInt)]
    entries: i64,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    first_view: Option<DateTime<Utc>>,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    last_view: Option<DateTime<Utc>>,
}

#[derive(QueryableByName)]
struct SlideRow {
    #[diesel(sql_type = Nullable<Text>)]
    slide_id: Option<String>,
    #[diesel(sql_type = Nullable<Integer>)]
    slide_index: Option<i32>,
    #[diesel(sql_type = BigInt)]
    entries: i64,
    #[diesel(sql_type = BigInt)]
    sessions: i64,
}

fn config_value(config: &MeasurementConfig) -> Value {
    serde_json::to_value(config).unwrap_or_else(|_| json!({ "enabled": false }))
}

fn slide_row_value(row: &SlideCountRow) -> Value {
    json!({
        "slide_id": &row.slide_id,
        "slideId": &row.slide_id,
        "slide_index": row.order,
        "order": row.order,
        "entries": row.entries,
        "sessions": row.sessions,
    })
}

fn base_summary(
    deck_id: &str,
    config: &MeasurementConfig,
    status: &str,
    opens: u64,
    sessions: u64,
    slide_entries: u64,
    rows: &[SlideCountRow],
    first_view: &str,
    last_view: &str,
) -> Value {
    let rendered: Vec<Value> = rows.iter().map(slide_row_value).collect();
    json!({
        "resource_type": "slides",
        "resource_id": deck_id,
        "source": "server-aggregate",
        "aggregate": true,
        "status": status,
        "measurement": config_value(config),
        "measurement_enabled": config.enabled,
        "disabled": !config.enabled,
        "available": config.enabled,
        "empty": config.enabled && opens == 0 && slide_entries == 0,
        "visitors_are_sessions": true,
        "views": opens,
        "opens": opens,
        "sessions": sessions,
        "slideEntries": slide_entries,
        "slide_entries": slide_entries,
        "firstView": first_view,
        "lastView": last_view,
        "first_view": first_view,
        "last_view": last_view,
        "slides": rendered,
        "perSlide": rendered,
        "rows": rendered,
        "retentionDays": config.retention_days,
        "retention_days": config.retention_days,
        "generatedAt": Utc::now().to_rfc3339(),
    })
}

fn parse_slide_rows(rows: Vec<SlideRow>, deck_slides: Option<&[String]>) -> Vec<SlideCountRow> {
    let mut ordered: Vec<SlideCountRow> = rows
        .into_iter()
        .map(|row| {
            let order = row.slide_index.unwrap_or(0).max(0) as usize;
            let slide_id = row
                .slide_id
                .filter(|id| !id.trim().is_empty())
                .unwrap_or_else(|| format!("slide-{}", order));
            SlideCountRow {
                slide_id,
                order,
                entries: row.entries.max(0) as u64,
                sessions: row.sessions.max(0) as u64,
            }
        })
        .collect();
    if let Some(deck_slides) = deck_slides {
        let mut full = Vec::with_capacity(deck_slides.len());
        for (index, slide_id) in deck_slides.iter().enumerate() {
            let found = ordered
                .iter()
                .find(|row| row.order == index || row.slide_id == *slide_id)
                .cloned();
            full.push(SlideCountRow {
                slide_id: if slide_id.trim().is_empty() {
                    format!("slide-{}", index)
                } else {
                    slide_id.clone()
                },
                order: index,
                entries: found.as_ref().map(|row| row.entries).unwrap_or(0),
                sessions: found.as_ref().map(|row| row.sessions).unwrap_or(0),
            });
        }
        full
    } else if ordered.is_empty() {
        Vec::new()
    } else {
        ordered.sort_by_key(|row| row.order);
        let max_order = ordered.last().map(|row| row.order).unwrap_or(0);
        let mut full = Vec::with_capacity(max_order + 1);
        for index in 0..=max_order {
            let found = ordered.iter().find(|row| row.order == index);
            full.push(SlideCountRow {
                slide_id: found
                    .map(|row| row.slide_id.clone())
                    .unwrap_or_else(|| format!("slide-{}", index + 1)),
                order: index,
                entries: found.map(|row| row.entries).unwrap_or(0),
                sessions: found.map(|row| row.sessions).unwrap_or(0),
            });
        }
        full
    }
}

/// Builds the aggregate-only, permission-filtered summary for one deck.
pub fn aggregate_for_deck(
    conn: &mut PgConnection,
    deck_id: &str,
    owner_id: &str,
    deck_slides: Option<&[String]>,
) -> Value {
    let config = measurement_config(conn, deck_id, owner_id);
    if !config.enabled {
        return base_summary(
            deck_id,
            &config,
            "disabled",
            0,
            0,
            0,
            &[],
            "",
            "",
        );
    }
    if let Err(error) = diesel::sql_query(
        "DELETE FROM slides_analytics_events \
         WHERE resource_id = $1 AND created_at < NOW() - ($2::int * INTERVAL '1 day')",
    )
    .bind::<Text, _>(deck_id)
    .bind::<Integer, _>(config.retention_days as i32)
    .execute(conn)
    {
        log::warn!("slides analytics retention prune failed for {deck_id}: {error}");
    }

    let totals = diesel::sql_query(
        "SELECT \
            COUNT(*) FILTER (WHERE event_type = 'open')::bigint AS opens, \
            COUNT(DISTINCT session_id) FILTER (WHERE event_type = 'open')::bigint AS sessions, \
            COUNT(*) FILTER (WHERE event_type = 'slide-enter')::bigint AS entries, \
            MIN(created_at) FILTER (WHERE event_type = 'open') AS first_view, \
            MAX(created_at) FILTER (WHERE event_type = 'open') AS last_view \
         FROM slides_analytics_events WHERE resource_id = $1",
    )
    .bind::<Text, _>(deck_id)
    .get_result::<TotalsRow>(conn);
    let totals = match totals {
        Ok(row) => row,
        Err(error) => {
            log::warn!("slides analytics aggregate failed for {deck_id}: {error}");
            return base_summary(deck_id, &config, "disabled", 0, 0, 0, &[], "", "");
        }
    };
    let raw_rows = match diesel::sql_query(
        "SELECT slide_id, slide_index, \
            COUNT(*) FILTER (WHERE event_type = 'slide-enter')::bigint AS entries, \
            COUNT(DISTINCT session_id) FILTER (WHERE event_type = 'slide-enter')::bigint AS sessions \
         FROM slides_analytics_events \
         WHERE resource_id = $1 AND event_type = 'slide-enter' \
         GROUP BY slide_id, slide_index \
         ORDER BY slide_index ASC NULLS LAST, slide_id ASC",
    )
    .bind::<Text, _>(deck_id)
    .load::<SlideRow>(conn)
    {
        Ok(rows) => rows,
        Err(error) => {
            log::warn!("slides analytics slide aggregate failed for {deck_id}: {error}");
            Vec::new()
        }
    };
    let rows = parse_slide_rows(raw_rows, deck_slides);
    let opens = totals.opens.max(0) as u64;
    let sessions = (totals.sessions.max(0) as u64).min(opens);
    let slide_entries = totals.entries.max(0) as u64;
    let status = if opens == 0 && slide_entries == 0 {
        CountStatus::Empty
    } else {
        CountStatus::Ready
    };
    let input = SlideCountInput {
        status,
        opens,
        sessions,
        slide_entries,
        slides: rows,
    };
    let summary = match summarize_slide_counts(&input) {
        Ok(summary) => summary,
        Err(error) => {
            log::warn!(
                "slides analytics inconsistent aggregate for {deck_id}: {}",
                error.code()
            );
            return base_summary(deck_id, &config, "disabled", 0, 0, 0, &[], "", "");
        }
    };
    let first_view = match totals.first_view {
        Some(value) => value.to_rfc3339(),
        None => String::new(),
    };
    let last_view = match totals.last_view {
        Some(value) => value.to_rfc3339(),
        None => String::new(),
    };
    base_summary(
        deck_id,
        &config,
        summary.status.as_str(),
        summary.opens,
        summary.sessions,
        summary.slide_entries,
        &summary.rows,
        &first_view,
        &last_view,
    )
}
