//! #3249 — the archive column of `okr_objectives`.
//!
//! Archiving is a reversible timestamp, never a delete. Including both
//! migration files keeps the change reversible and the column modelled in
//! `botschema` (#1497) instead of being copied into `botanalytics`.

const UP: &str = include_str!("../../botserver/migrations/6.9.23-objective-archive/up.sql");
const DOWN: &str = include_str!("../../botserver/migrations/6.9.23-objective-archive/down.sql");

#[test]
fn archived_at_is_a_reversible_column() {
    assert!(
        UP.contains("ADD COLUMN IF NOT EXISTS archived_at TIMESTAMPTZ"),
        "up.sql must add the nullable archive timestamp"
    );
    assert!(
        DOWN.contains("DROP COLUMN IF EXISTS archived_at"),
        "down.sql must drop the archive timestamp"
    );
    assert!(
        !UP.contains("archived_at TIMESTAMPTZ NOT NULL"),
        "archived_at must stay nullable: NULL is the live state"
    );
    for statement in ["DELETE FROM", "ON DELETE CASCADE", "TRUNCATE", "DROP TABLE"] {
        assert!(
            !UP.contains(statement),
            "the archive lifecycle never deletes a row ({statement})"
        );
    }
}

#[test]
fn botschema_models_the_archive_column_once() {
    let source = include_str!("goals.rs");
    let column = ["archived_", "at -> Nullable<Timestamptz>"].concat();
    assert!(
        source.contains(&column),
        "botschema::okr_objectives must model the archive timestamp"
    );
}
