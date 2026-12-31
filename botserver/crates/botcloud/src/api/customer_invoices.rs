use super::*;

/// `GET /api/cloud/invoices`
pub(crate) async fn list_invoices(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let mut conn = service.pool().get().map_err(|_| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            "Invoice service unavailable".to_string(),
        )
    })?;

    let user_branch_id = get_branch_id_from_jwt(&headers, &mut conn).map_err(|_| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            "Invoice service unavailable".to_string(),
        )
    })?;
    let user_branch_id = require_invoice_branch_scope(user_branch_id)?;

    use botbilling::schema::billing_invoices::dsl::*;
    let query = billing_invoices
        .filter(branch_id.eq(user_branch_id))
        .select((
            id,
            invoice_number,
            customer_name,
            total,
            amount_due,
            amount_paid,
            currency,
            status,
            issue_date,
            due_date,
            paid_at,
        ));

    let invs = query
        .order(issue_date.desc())
        .limit(51)
        .load::<(
            Uuid,
            String,
            String,
            bigdecimal::BigDecimal,
            bigdecimal::BigDecimal,
            bigdecimal::BigDecimal,
            String,
            String,
            chrono::NaiveDate,
            chrono::NaiveDate,
            Option<chrono::DateTime<chrono::Utc>>,
        )>(&mut conn)
        .map_err(|_| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                "Invoice service unavailable".to_string(),
            )
        })?;

    let truncated = invs.len() > 50;
    let result: Vec<serde_json::Value> = invs
        .into_iter()
        .take(50)
        .map(
            |(iid, inum, cname, tot, due, paid, curr, stat, idate, ddate, pdate)| {
                serde_json::json!({
                    "id": iid,
                    "number": inum,
                    "customer": cname,
                    "total": tot.to_string(),
                    "amount_due": due.to_string(),
                    "amount_paid": paid.to_string(),
                    "currency": curr,
                    "status": stat,
                    "issue_date": idate.to_string(),
                    "due_date": ddate.to_string(),
                    "paid_at": pdate,
                })
            },
        )
        .collect();

    Ok(Json(
        serde_json::json!({ "invoices": result, "branch_scoped": true, "truncated": truncated }),
    ))
}

fn require_invoice_branch_scope(branch_id: Option<Uuid>) -> Result<Uuid, (StatusCode, String)> {
    branch_id.ok_or((
        StatusCode::FORBIDDEN,
        "No verified tenant scope for invoices".to_string(),
    ))
}

#[cfg(test)]
mod invoice_scope_tests {
    use super::*;

    #[test]
    fn invoice_listing_denies_missing_verified_branch_scope() {
        assert!(matches!(
            require_invoice_branch_scope(None),
            Err((StatusCode::FORBIDDEN, _))
        ));
    }

    #[test]
    fn invoice_listing_accepts_verified_branch_scope() {
        let branch = Uuid::new_v4();
        assert_eq!(require_invoice_branch_scope(Some(branch)), Ok(branch));
    }
}
