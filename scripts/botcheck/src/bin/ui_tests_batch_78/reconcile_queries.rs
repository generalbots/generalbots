use super::reconcile_model::{jobs_reconcile, RawJob, Reconciled, Row, Verification};

pub fn jobs_reconcile_pages(pages: &[Vec<RawJob>], verification: Option<&Verification>) -> Reconciled {
    let mut attempts: Vec<RawJob> = Vec::new();
    for page in pages {
        for job in page {
            if !job.id.is_empty() {
                attempts.push(job.clone());
            }
        }
    }
    jobs_reconcile(&attempts, verification)
}

pub fn jobs_reconcile_rows<'a>(recon: &'a Reconciled, filter: &str) -> Vec<&'a Row> {
    match filter {
        "failing" => recon
            .rows
            .iter()
            .filter(|row| {
                row.is_latest
                    && (row.last_outcome == "failed"
                        || row.last_outcome == "conflict"
                        || row.last_outcome == "planned")
            })
            .collect(),
        "recovered" => recon
            .rows
            .iter()
            .filter(|row| {
                row.is_latest
                    && row.last_outcome == "imported"
                    && (row.initial_outcome == "failed" || row.initial_outcome == "conflict")
            })
            .collect(),
        "unverified" => recon
            .rows
            .iter()
            .filter(|row| {
                row.is_latest
                    && row.last_outcome == "imported"
                    && row.verification != "verified"
            })
            .collect(),
        _ => recon.rows.iter().collect(),
    }
}
