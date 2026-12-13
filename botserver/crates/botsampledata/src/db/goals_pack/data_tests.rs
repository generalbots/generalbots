//! The pack is backed by the data the demo actually ships (#3229).
//!
//! The goal pack lives in this crate and the season rows live in the bot
//! template, so nothing at compile time stops the two from drifting: a key
//! result could announce 42 % while `seed-demo.bas` sums to 39 %. These tests
//! read the shipped `seed-demo.bas`, re-derive the numbers and compare them with
//! the pack, and check every `SAVE`/`UPDATE` column against the bot's
//! `tables.bas` — the storage the programs rely on.
//!
//! Offline on purpose: the arithmetic is the file's, not a database's.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use super::*;

/// Root of the repository (this crate is `botserver/crates/botsampledata`).
fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn dialog_dir() -> PathBuf {
    repo_root()
        .join("bottemplates")
        .join("clothing-retailer")
        .join("clothing-retailer.gbai")
        .join("clothing-retailer.gbdialog")
}

fn read(path: &std::path::Path) -> String {
    std::fs::read_to_string(path)
        .unwrap_or_else(|error| panic!("cannot read {}: {error}", path.display()))
}

/// Every `.bas` in the pack, sorted for a stable order.
fn program_sources() -> Vec<(String, String)> {
    let mut sources: Vec<(String, String)> = std::fs::read_dir(dialog_dir())
        .unwrap_or_else(|error| panic!("cannot list {}: {error}", dialog_dir().display()))
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().and_then(|extension| extension.to_str()) == Some("bas"))
        .map(|path| {
            let stem = path
                .file_stem()
                .and_then(|stem| stem.to_str())
                .unwrap_or_default()
                .to_string();
            let source = read(&path);
            (stem, source)
        })
        .collect();
    sources.sort();
    sources
}

/// The `retail_*` tables of `tables.bas` and their declared columns.
fn declared_columns() -> HashMap<String, HashSet<String>> {
    let source = read(&dialog_dir().join("tables.bas"));
    let mut tables: HashMap<String, HashSet<String>> = HashMap::new();
    let mut current: Option<String> = None;
    for line in source.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('\'') {
            continue;
        }
        let upper = trimmed.to_uppercase();
        if let Some(rest) = upper.strip_prefix("TABLE ") {
            let name = rest.split_whitespace().next().unwrap_or_default();
            tables.insert(name.to_lowercase(), HashSet::new());
            current = Some(name.to_lowercase());
            continue;
        }
        if upper == "END TABLE" {
            current = None;
            continue;
        }
        if let (Some(table), Some(column)) = (current.as_ref(), trimmed.split_whitespace().next()) {
            tables
                .entry(table.clone())
                .or_default()
                .insert(column.to_lowercase());
        }
    }
    tables
}

/// The integer after `"key":` on one line (map literals stay on one line).
fn field(line: &str, key: &str) -> Option<f64> {
    let marker = format!("\"{key}\":");
    let start = line.find(&marker)? + marker.len();
    let tail = line[start..].trim_start();
    let number: String = tail
        .chars()
        .take_while(|character| character.is_ascii_digit() || *character == '.')
        .collect();
    number.parse().ok()
}

/// The quoted table of a `SAVE "table", …` / `UPDATE "table", …` statement.
fn statement_table(line: &str, keyword: &str) -> Option<String> {
    let trimmed = line.trim_start();
    let rest = trimmed.strip_prefix(keyword)?;
    let rest = rest.trim_start().strip_prefix('"')?;
    let end = rest.find('"')?;
    Some(rest[..end].to_lowercase())
}

/// The keys of the `#{…}` map on one line. A fragment only counts as a key when
/// the closing quote is followed by `:` — a comma inside an argument list
/// (`DATEADD(today, 3, "day")`) must not read as `"day"`.
fn map_keys(line: &str) -> Vec<String> {
    let Some(start) = line.find("#{") else {
        return Vec::new();
    };
    let body = &line[start + 2..];
    let end = body.find('}').unwrap_or(body.len());
    body[..end]
        .split(',')
        .filter_map(|pair| {
            let pair = pair.trim();
            let key = pair.strip_prefix('"')?;
            let end = key.find('"')?;
            key[end + 1..]
                .trim_start()
                .starts_with(':')
                .then(|| key[..end].to_lowercase())
        })
        .collect()
}

/// The filter argument of an `UPDATE "table", "filter", #{…}` line.
fn update_filter(line: &str) -> Option<String> {
    let rest = line.trim_start().strip_prefix("UPDATE")?.trim_start();
    let rest = rest.strip_prefix('"')?;
    let table_end = rest.find('"')?;
    let after_table = &rest[table_end + 1..];
    let filter_start = after_table.find('"')? + 1;
    let filter_end = after_table[filter_start..].find('"')? + filter_start;
    Some(after_table[filter_start..filter_end].to_string())
}

#[test]
fn the_seed_demo_rows_are_the_numbers_the_pack_announces() {
    let seed = read(&dialog_dir().join("seed-demo.bas"));
    let rows: Vec<&str> = seed
        .lines()
        .filter(|line| line.trim_start().starts_with("SAVE \"retail_sku\""))
        .collect();
    assert_eq!(rows.len(), 10, "the demo season ships ten SKU rows");

    let mut bought = 0.0;
    let mut sold = 0.0;
    let mut full_price = 0.0;
    let mut on_hand = 0.0;
    let mut at_reorder = 0;
    for row in &rows {
        let row_bought = field(row, "units_bought").expect("units_bought");
        let row_sold = field(row, "units_sold").expect("units_sold");
        bought += row_bought;
        sold += row_sold;
        full_price += field(row, "full_price_units").expect("full_price_units");
        on_hand += field(row, "on_hand").expect("on_hand");
        if field(row, "on_hand").expect("on_hand")
            <= field(row, "reorder_point").expect("reorder_point")
        {
            at_reorder += 1;
        }
    }
    assert_eq!(
        (bought, sold, full_price, on_hand),
        (1_202.0, 505.0, 436.0, 697.0)
    );
    assert_eq!(
        at_reorder, 3,
        "three sizes sit at or below their reorder point"
    );

    let pack = clothing_retailer_pack();
    let sell_through = pack
        .objectives
        .iter()
        .find(|objective| objective.focus == Focus::SellThrough)
        .expect("sell-through objective");
    let value = |title: &str| {
        sell_through
            .key_results
            .iter()
            .find(|key_result| key_result.title == title)
            .unwrap_or_else(|| panic!("{title} is not part of the sell-through objective"))
            .current_value
    };

    let rate = (sold / bought * 1000.0).round() / 10.0;
    assert_eq!(value("Summer collection sell-through"), rate);
    assert_eq!(rate, 42.0);
    assert_eq!(value("Full-price units sold"), full_price);
    // 697 on hand at 505 sold over the 42-day season window: 58 days of cover.
    let cover = (on_hand / (sold / 42.0)).round();
    assert_eq!(value("Stock cover days on the summer buy"), cover);
    assert_eq!(cover, 58.0);
}

#[test]
fn the_programs_take_their_first_checkpoint_from_an_empty_season() {
    let pack = clothing_retailer_pack();
    let current = |focus: Focus, title: &str| {
        pack.objectives
            .iter()
            .find(|objective| objective.focus == focus)
            .and_then(|objective| {
                objective
                    .key_results
                    .iter()
                    .find(|key_result| key_result.title == title)
            })
            .unwrap_or_else(|| panic!("{title} is not part of {}", focus.label()))
            .current_value
    };

    // No alert and no approved post exists in the seeded season, so the first
    // checkpoint of each program writes the same value the pack displays.
    assert_eq!(
        current(Focus::Restock, "Low-stock alerts resolved same day"),
        0.0
    );
    assert_eq!(
        current(Focus::CampaignReach, "Approved campaign posts"),
        0.0
    );
}

#[test]
fn every_save_and_update_column_is_declared_in_tables_bas() {
    let tables = declared_columns();
    assert!(
        tables.contains_key("retail_season"),
        "tables.bas names retail_season"
    );
    assert!(
        tables.contains_key("retail_sku"),
        "tables.bas names retail_sku"
    );
    assert!(
        tables.contains_key("retail_post"),
        "tables.bas names retail_post"
    );
    assert!(
        tables.contains_key("retail_alert"),
        "tables.bas names retail_alert"
    );

    for (stem, source) in program_sources() {
        for (index, line) in source.lines().enumerate() {
            for keyword in ["SAVE", "UPDATE"] {
                let Some(table) = statement_table(line, keyword) else {
                    continue;
                };
                let declared = tables.get(&table).unwrap_or_else(|| {
                    panic!(
                        "{stem}.bas:{}: {keyword} writes undeclared table {table}",
                        index + 1
                    )
                });
                for key in map_keys(line) {
                    assert!(
                        declared.contains(&key),
                        "{stem}.bas:{}: {table}.{key} is written but tables.bas does not declare it",
                        index + 1
                    );
                }
            }
        }
    }
}

#[test]
fn update_filters_pass_a_bare_value_the_engine_quotes_itself() {
    // `execute_update` runs `parse_filter_clause`, which wraps the value in SQL
    // quotes. Passing `id='x'` stores the quotes as data (`id = '''x'''`) and
    // updates nothing, so a quoted value is a silent no-op, not a style nit.
    let mut updates = 0;
    for (stem, source) in program_sources() {
        for (index, line) in source.lines().enumerate() {
            let Some(filter) = update_filter(line) else {
                continue;
            };
            updates += 1;
            assert!(
                !filter.contains("='") && !filter.contains("=\""),
                "{stem}.bas:{}: UPDATE filter {filter:?} quotes its value; the engine quotes it",
                index + 1
            );
        }
    }
    assert!(
        updates >= 3,
        "the pack updates a draft, a season and an alert"
    );
}
