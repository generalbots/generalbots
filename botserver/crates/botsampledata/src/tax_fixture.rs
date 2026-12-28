//! Deterministic, branch-scoped Tax fixtures for the sample tenant (#4778).
//!
//! The same writer is used by the legacy sample-tenant seed and the common
//! sample-data pack. UUIDv5 ids make both entry points safe to run repeatedly
//! without creating duplicate fiscal documents or calculation history.

use diesel::prelude::*;
use diesel::sql_query;
use diesel::sql_types::{Bool, Double, Text, Uuid as SqlUuid};
use uuid::Uuid;

const ISSUER_CNPJ: &str = "00000000000191";
const RECIPIENT_CNPJ: &str = "00000000000283";

/// Returns every object owned by the tax fixture, grouped by its table for the
/// branch-pack ledger. Keeping this list in one place prevents the seed and
/// the disable path from drifting apart.
pub(crate) fn fixture_objects(branch_id: Uuid) -> Vec<(&'static str, Uuid)> {
    [
        ("brazil_nfe", fixture_id(branch_id, "nfe:authorized")),
        ("brazil_nfe", fixture_id(branch_id, "nfe:rejected")),
        ("brazil_nfse", fixture_id(branch_id, "nfse:issued")),
        ("brazil_nfse", fixture_id(branch_id, "nfse:pending")),
        ("brazil_cte", fixture_id(branch_id, "cte:authorized")),
        ("brazil_sped", fixture_id(branch_id, "sped:contribuicoes")),
        ("brazil_sped", fixture_id(branch_id, "sped:fiscal")),
        ("tax_calculations", fixture_id(branch_id, "calculation:consulting")),
    ]
    .into_iter()
    .collect()
}

fn fixture_id(branch_id: Uuid, key: &str) -> Uuid {
    Uuid::new_v5(&branch_id, format!("tax:v1:{key}").as_bytes())
}

fn table_exists(conn: &mut diesel::PgConnection, name: &str) -> Result<bool, String> {
    #[derive(diesel::QueryableByName)]
    struct Exists {
        #[diesel(sql_type = Bool)]
        exists: bool,
    }

    sql_query("SELECT to_regclass($1) IS NOT NULL AS exists")
        .bind::<Text, _>(format!("public.{name}"))
        .get_result::<Exists>(conn)
        .map(|row| row.exists)
        .map_err(|error| error.to_string())
}

fn insert_nfe(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    id: Uuid,
    number: &str,
    status: &str,
    total: f64,
    age_days: i32,
) -> Result<usize, String> {
    sql_query(
        "INSERT INTO brazil_nfe
            (id, number, series, emitter_cnpj, recipient_cnpj, total, status, created_at, branch_id)
         VALUES ($1, $2, '1', $3, $4, $5, $6, NOW() - ($7 * INTERVAL '1 day'), $8)
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(id)
    .bind::<Text, _>(number)
    .bind::<Text, _>(ISSUER_CNPJ)
    .bind::<Text, _>(RECIPIENT_CNPJ)
    .bind::<Double, _>(total)
    .bind::<Text, _>(status)
    .bind::<diesel::sql_types::Integer, _>(age_days)
    .bind::<SqlUuid, _>(branch_id)
    .execute(conn)
    .map_err(|error| error.to_string())
}

fn insert_nfse(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    id: Uuid,
    number: &str,
    status: &str,
    total: f64,
    age_days: i32,
) -> Result<usize, String> {
    sql_query(
        "INSERT INTO brazil_nfse
            (id, number, service_code, provider_cnpj, total, status, created_at, branch_id)
         VALUES ($1, $2, '0101', $3, $4, $5, NOW() - ($6 * INTERVAL '1 day'), $7)
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(id)
    .bind::<Text, _>(number)
    .bind::<Text, _>(ISSUER_CNPJ)
    .bind::<Double, _>(total)
    .bind::<Text, _>(status)
    .bind::<diesel::sql_types::Integer, _>(age_days)
    .bind::<SqlUuid, _>(branch_id)
    .execute(conn)
    .map_err(|error| error.to_string())
}

fn insert_cte(conn: &mut diesel::PgConnection, branch_id: Uuid, id: Uuid) -> Result<usize, String> {
    sql_query(
        "INSERT INTO brazil_cte
            (id, number, sender_cnpj, recipient_cnpj, modality, total, status, created_at, branch_id)
         VALUES ($1, 'CT-e-2026-0001', $2, $3, 'road', 780.00, 'authorized',
                 NOW() - INTERVAL '2 days', $4)
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(id)
    .bind::<Text, _>(ISSUER_CNPJ)
    .bind::<Text, _>(RECIPIENT_CNPJ)
    .bind::<SqlUuid, _>(branch_id)
    .execute(conn)
    .map_err(|error| error.to_string())
}

fn insert_sped(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    id: Uuid,
    period: &str,
    kind: &str,
) -> Result<usize, String> {
    sql_query(
        "INSERT INTO brazil_sped (id, period, kind, status, created_at, branch_id)
         VALUES ($1, $2, $3, 'generated', NOW() - INTERVAL '1 day', $4)
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(id)
    .bind::<Text, _>(period)
    .bind::<Text, _>(kind)
    .bind::<SqlUuid, _>(branch_id)
    .execute(conn)
    .map_err(|error| error.to_string())
}

fn insert_calculation(conn: &mut diesel::PgConnection, branch_id: Uuid, id: Uuid) -> Result<usize, String> {
    sql_query(
        "INSERT INTO tax_calculations
            (id, branch_id, service_name, service_value, irpj, csll, pis_cofins, iss,
             total_taxes, effective_rate, rate_source, created_at)
         VALUES ($1, $2, 'Sample consulting service', 10000.00, 480.00, 288.00,
                 365.00, 500.00, 1633.00, 16.33, 'sample', NOW() - INTERVAL '1 day')
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(id)
    .bind::<SqlUuid, _>(branch_id)
    .execute(conn)
    .map_err(|error| error.to_string())
}

/// Seed the complete tax fixture when the owning tables are available.
/// Missing optional tables are skipped so a partial installation can still
/// seed the other sample domains; current migrations create all four document
/// tables before sample-data seeding runs.
pub(crate) fn seed_tax_rows(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
) -> Result<usize, String> {
    let ids = fixture_objects(branch_id);
    let mut inserted = 0;

    if table_exists(conn, "brazil_nfe")? {
        inserted += insert_nfe(conn, branch_id, ids[0].1, "NFe-2026-0001", "authorized", 1250.00, 5)?;
        inserted += insert_nfe(conn, branch_id, ids[1].1, "NFe-2026-0002", "rejected", 890.00, 4)?;
    }
    if table_exists(conn, "brazil_nfse")? {
        inserted += insert_nfse(conn, branch_id, ids[2].1, "NFS-e-2026-001", "issued", 480.00, 3)?;
        inserted += insert_nfse(conn, branch_id, ids[3].1, "NFS-e-2026-002", "pending", 720.00, 1)?;
    }
    if table_exists(conn, "brazil_cte")? {
        inserted += insert_cte(conn, branch_id, ids[4].1)?;
    }
    if table_exists(conn, "brazil_sped")? {
        inserted += insert_sped(conn, branch_id, ids[5].1, "2026-01", "contribuicoes")?;
        inserted += insert_sped(conn, branch_id, ids[6].1, "2026-01", "fiscal")?;
    }
    if table_exists(conn, "tax_calculations")? {
        inserted += insert_calculation(conn, branch_id, ids[7].1)?;
    }

    Ok(inserted)
}

#[cfg(test)]
mod tests {
    use super::fixture_objects;
    use std::collections::HashSet;
    use uuid::Uuid;

    #[test]
    fn fixture_ids_are_deterministic_and_branch_scoped() {
        let first_branch = Uuid::new_v4();
        let second_branch = Uuid::new_v4();
        let first = fixture_objects(first_branch);
        let repeat = fixture_objects(first_branch);
        let second = fixture_objects(second_branch);

        assert_eq!(first, repeat);
        assert!(first.iter().map(|(_, id)| id).collect::<HashSet<_>>().len() == first.len());
        assert!(first.iter().zip(second.iter()).all(|((_, left), (_, right))| left != right));
    }

    #[test]
    fn fixture_covers_all_tax_acceptance_surfaces() {
        let objects = fixture_objects(Uuid::new_v4());
        assert_eq!(objects.len(), 8);
        assert_eq!(objects.iter().filter(|(table, _)| *table == "brazil_nfe").count(), 2);
        assert_eq!(objects.iter().filter(|(table, _)| *table == "brazil_nfse").count(), 2);
        assert_eq!(objects.iter().filter(|(table, _)| *table == "brazil_cte").count(), 1);
        assert_eq!(objects.iter().filter(|(table, _)| *table == "brazil_sped").count(), 2);
        assert_eq!(objects.iter().filter(|(table, _)| *table == "tax_calculations").count(), 1);
    }
}
