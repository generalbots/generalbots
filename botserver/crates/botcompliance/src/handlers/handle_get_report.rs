use super::*;

pub async fn handle_get_report(
    State(pool): State<Arc<crate::DbPool>>,
    headers: HeaderMap,
    Query(query): Query<ListChecksQuery>,
) -> Result<Json<ComplianceReport>, ComplianceError> {
    let result = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|e| ComplianceError::Database(e.to_string()))?;
        let now = Utc::now();
        let branch_id = crate::branch_scope::resolve_branch(&headers, &pool);

        let mut db_query = compliance_checks::table
            .filter(compliance_checks::branch_id.eq(branch_id))
            .into_boxed();

        let check_type_filter = query.check_type.clone();
        if let Some(check_type) = query.check_type {
            db_query = db_query.filter(compliance_checks::check_type.eq(check_type));
        }

        let db_checks: Vec<DbComplianceCheck> = db_query
            .order(compliance_checks::updated_at.desc())
            // #3080 — the same sample the Checks tab reads.
            .limit(crate::storage::SCORE_SAMPLE_LIMIT)
            .load(&mut conn)
            .map_err(|e| ComplianceError::Database(e.to_string()))?;

        let mut results = Vec::new();

        for check in db_checks {
            results.push(db_check_to_result(check, vec![]));
        }

        // #3080 — the KYC facts of every reviewed customer are controls too.
        // They are computed from the same assessment the CRM panel shows, so
        // the report's score and the panel cannot disagree.
        if crate::kyc_controls::includes_kyc(check_type_filter.as_deref()) {
            let derived = crate::kyc_controls::list(
                &mut conn,
                branch_id,
                crate::storage::SCORE_SAMPLE_LIMIT,
                None,
            )?;
            // Same sample as the Checks tab: derived controls plus stored rows,
            // never more than `SCORE_SAMPLE_LIMIT` in total.
            let room = usize::try_from(crate::storage::SCORE_SAMPLE_LIMIT)
                .unwrap_or(usize::MAX)
                .saturating_sub(derived.len());
            results.truncate(room);
            results.extend(derived);
        }

        let total_controls = results.len();
        let compliant_count = results
            .iter()
            .filter(|check| check.status == crate::types::ComplianceStatus::Compliant)
            .count();
        // #3080 — one shared definition, so the report cannot disagree with the
        // Checks tab the reviewer compares it against.
        let score = crate::storage::overall_score(&results);

        let all_issues: Vec<DbComplianceIssue> = compliance_issues::table
            .filter(compliance_issues::branch_id.eq(branch_id))
            .load(&mut conn)
            .unwrap_or_else(|e| {
                log::warn!("Failed to load compliance issues: {e}");
                Vec::new()
            });

        let mut critical = 0;
        let mut high = 0;
        let mut medium = 0;
        let mut low = 0;

        for issue in &all_issues {
            match issue.severity.as_str() {
                "critical" => critical += 1,
                "high" => high += 1,
                "medium" => medium += 1,
                "low" => low += 1,
                _ => {}
            }
        }

        Ok::<_, ComplianceError>(ComplianceReport {
            generated_at: now,
            overall_score: score,
            total_controls_checked: total_controls,
            compliant_controls: compliant_count,
            total_issues: all_issues.len(),
            critical_issues: critical,
            high_issues: high,
            medium_issues: medium,
            low_issues: low,
            results,
        })
    })
    .await
    .map_err(|e| ComplianceError::Internal(e.to_string()))??;

    Ok(Json(result))
}
pub async fn handle_upload_evidence(
    State(_pool): State<Arc<crate::DbPool>>,
    headers: HeaderMap,
    mut multipart: axum::extract::Multipart,
) -> Result<Json<serde_json::Value>, ComplianceError> {
    // #2132 — refuse an oversized body before it is buffered.
    botsecurity_core::upload_policy::check_declared_length(
        botsecurity_core::upload_policy::UploadClass::Evidence,
        &headers,
    )
    .map_err(|error| {
        ComplianceError::Validation(
            botsecurity_core::upload_policy::rejection_message(&error, &headers).1,
        )
    })?;

    let mut file_name = String::new();
    let mut content_type = String::new();
    let mut file_bytes: Vec<u8> = Vec::new();
    let mut category = String::new();
    let mut file_size = 0usize;

    while let Some(field) = multipart.next_field().await.map_err(|e| ComplianceError::Internal(e.to_string()))? {
        let name = field.name().unwrap_or("").to_string();
        match name.as_str() {
            "file" => {
                file_name = field.file_name().unwrap_or("unknown").to_string();
                content_type = field.content_type().map(str::to_string).unwrap_or_else(String::new);
                let data = field.bytes().await.map_err(|e| ComplianceError::Internal(e.to_string()))?;
                file_size = data.len();
                file_bytes = data.to_vec();
            }
            "category" => {
                category = field.text().await.map_err(|e| ComplianceError::Internal(e.to_string()))?;
            }
            _ => {}
        }
    }

    // #2132 — the extension, the declared type and the magic bytes must agree.
    let upload = botsecurity_core::upload_policy::validate_upload(
        botsecurity_core::upload_policy::UploadClass::Evidence,
        &file_name,
        &content_type,
        &file_bytes,
    )
    .map_err(|error| {
        ComplianceError::Validation(
            botsecurity_core::upload_policy::rejection_message(&error, &headers).1,
        )
    })?;
    let file_name = upload.filename;

    let evidence_id = Uuid::new_v4();

    Ok(Json(serde_json::json!({
        "success": true,
        "evidence_id": evidence_id,
        "file_name": file_name,
        "category": category,
        "file_size": file_size,
        "uploaded_at": Utc::now().to_rfc3339()
    })))
}
