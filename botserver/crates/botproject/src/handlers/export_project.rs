use super::*;

fn download_bytes_response(
    content_type: &str,
    filename: &str,
    body: Vec<u8>,
    extra_header: Option<(&'static str, &'static str)>,
) -> axum::response::Response {
    let mut headers = botsecurity_core::content_disposition::private_attachment_headers(filename);
    let media_type = axum::http::HeaderValue::from_str(content_type)
        .unwrap_or_else(|_| axum::http::HeaderValue::from_static("application/octet-stream"));
    headers.insert(axum::http::header::CONTENT_TYPE, media_type);
    let mut response = (headers, body).into_response();
    if let Some((name, value)) = extra_header {
        if let (Ok(header_name), Ok(header_value)) = (
            axum::http::HeaderName::from_bytes(name.as_bytes()),
            axum::http::HeaderValue::from_str(value),
        ) {
            response.headers_mut().insert(header_name, header_value);
        }
    }
    response
}

fn download_response(
    content_type: &str,
    filename: &str,
    body: String,
    extra_header: Option<(&'static str, &'static str)>,
) -> axum::response::Response {
    download_bytes_response(content_type, filename, body.into_bytes(), extra_header)
}

/// P06 — refuse a regenerated XML download when the model's resource unit
/// scaling provenance is unknown, instead of writing a guessed ratio.
fn xml_export_refusal(error: export::ExportError) -> axum::response::Response {
    log::warn!(
        "project XML export refused: code={} entity={} source_uid={:?} name={:?}",
        error.code(),
        error.entity(),
        error.source_uid(),
        error.name()
    );
    let units = error.units_error();
    let payload = serde_json::json!({
        "error": "Project XML export refused: unknown resource unit scaling version.",
        "code": error.code(),
        "format": "xml",
        "entity": error.entity(),
        "source_uid": error.source_uid(),
        "name": error.name(),
        "record_version": units.record_version,
        "project_version": units.project_version,
        "detail": error.to_string(),
        "message": "No XML file was exported and the project was left unchanged. Unknown resource unit scaling versions cannot be written as if they were percentage points.",
        "durable": false,
    });
    (StatusCode::CONFLICT, Json(payload)).into_response()
}

fn xml_export_response(
    project: &Project,
    tasks: &[ProjectTask],
    resources: &[Resource],
    assignments: &[ResourceAssignment],
    base: &str,
    header_format: &'static str,
) -> axum::response::Response {
    match export::export_ms_project_xml_checked(project, tasks, resources, assignments) {
        Ok(body) => download_response(
            "application/xml; charset=utf-8",
            &format!("{base}.xml"),
            body,
            Some(("x-gb-export-format", header_format)),
        ),
        Err(error) => xml_export_refusal(error),
    }
}

/// Export a project to MS Project XML (default), CSV, or JSON as a file
/// download. `format=capabilities` reports separate read/write/XML support;
/// `format=mpp` is a native-only request and never silently returns XML.
pub async fn export_project(
    State(service): State<Arc<ProjectService>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(project_id): Path<Uuid>,
    Query(query): Query<ExportQuery>,
) -> Result<axum::response::Response, ApiError> {
    let project = require_project(&service, &user, project_id).await?;
    let retained_source = service
        .authorized_retained_source(project.id, project.organization_id)
        .await;
    let retained_available = retained_source.is_some();
    let tasks = service.get_tasks_for_project(project_id).await;
    let resources = service.get_resources_for_project(project_id).await;
    let assignments = service.get_assignments_for_project(project_id).await;

    let format = query
        .format
        .unwrap_or_else(|| "xml".to_string())
        .to_lowercase();
    let base = export::sanitize_filename(&project.name);
    let slot = query.slot.or(query.baseline).unwrap_or(0).min(10);

    // #4278 — a chosen output that cannot carry baseline/actual fields must
    // name every affected row and require an explicit decision.
    if format == "csv" && query.acknowledge_loss != Some(true) {
        let task_has_tracking = |task: &ProjectTask| {
            task.actual_start.is_some()
                || task.actual_finish.is_some()
                || task.actual_hours.is_some()
                || !task.actual_work.is_empty()
                || task.remaining_duration_days.is_some()
                || task.remaining_work_hours.is_some()
                || task.physical_percent_complete.is_some()
                || task.percent_work_complete.is_some()
                || task.fixed_cost.is_some()
        };
        let baseline_task_ids: std::collections::HashSet<Uuid> = project
            .baselines
            .iter()
            .flat_map(|slot| slot.revisions.iter())
            .flat_map(|revision| revision.tasks.iter().map(|task| task.task_id))
            .collect();
        let unsupported_fields = !project.baselines.is_empty()
            || project.status_date.is_some()
            || tasks.iter().any(|task| task_has_tracking(task));
        if unsupported_fields {
            let mut affected_rows: Vec<String> = tasks
                .iter()
                .filter(|task| task_has_tracking(*task) || baseline_task_ids.contains(&task.id))
                .map(|task| format!("{} — {}", task.wbs, task.name))
                .collect();
            if affected_rows.is_empty() {
                affected_rows.push(format!("project — {}", project.name));
            }
            let mut fields = vec![
                "baselines".to_string(),
                "status_date".to_string(),
                "actual_start".to_string(),
                "actual_finish".to_string(),
                "actual_work".to_string(),
                "actual_hours".to_string(),
                "remaining_duration_days".to_string(),
                "remaining_work_hours".to_string(),
                "physical_percent_complete".to_string(),
                "percent_work_complete".to_string(),
                "fixed_cost".to_string(),
            ];
            fields.retain(|field| match field.as_str() {
                "baselines" => !project.baselines.is_empty(),
                "status_date" => project.status_date.is_some(),
                "actual_start" => tasks.iter().any(|task| task.actual_start.is_some()),
                "actual_finish" => tasks.iter().any(|task| task.actual_finish.is_some()),
                "actual_work" => tasks.iter().any(|task| !task.actual_work.is_empty()),
                "actual_hours" => tasks.iter().any(|task| task.actual_hours.is_some()),
                "remaining_duration_days" => tasks.iter().any(|task| task.remaining_duration_days.is_some()),
                "remaining_work_hours" => tasks.iter().any(|task| task.remaining_work_hours.is_some()),
                "physical_percent_complete" => tasks.iter().any(|task| task.physical_percent_complete.is_some()),
                "percent_work_complete" => tasks.iter().any(|task| task.percent_work_complete.is_some()),
                "fixed_cost" => tasks.iter().any(|task| task.fixed_cost.is_some()),
                _ => true,
            });
            let payload = serde_json::json!({
                "error": "CSV export does not carry approved baseline slots or status-date actuals.",
                "unsupported_fields": fields,
                "affected_rows": affected_rows,
                "baseline_slots": project.baselines.iter().map(|value| value.slot).collect::<Vec<_>>(),
                "required_decision": "Repeat the export with acknowledge_loss=true to export the reduced CSV, or choose XML/JSON to preserve these fields.",
            });
            return Ok((StatusCode::CONFLICT, Json(payload)).into_response());
        }
    }

    match format.as_str() {
        "capabilities" => {
            return Ok(Json(export::mpp::capabilities_json()).into_response());
        }
        "original-info" | "original_info" => {
            let payload = match retained_source.as_ref() {
                Some(record) => match record.decode_bytes() {
                    Ok(_) => {
                        let mut metadata = record.metadata_json();
                        if let Some(object) = metadata.as_object_mut() {
                            let preserved_available = record
                                .candidate
                                .as_ref()
                                .map(|candidate| {
                                    candidate.revision == project.revision
                                        && candidate.decode_bytes().is_ok()
                                })
                                .unwrap_or(false);
                            object.insert(
                                "preserved_available".to_string(),
                                serde_json::json!(preserved_available),
                            );
                            object.insert(
                                "preserved_download_format".to_string(),
                                serde_json::json!("preserved"),
                            );
                            object.insert(
                                "regenerated_fallback_format".to_string(),
                                serde_json::json!("xml"),
                            );
                        }
                        metadata
                    }
                    Err(error) => {
                        log::warn!(
                            "retained project source integrity failure project={project_id}: {error}"
                        );
                        serde_json::json!({
                            "available": false,
                            "reason": "retained_source_corrupt",
                            "message": "The retained original source failed integrity verification and will not be served; export the regenerated Project XML copy instead."
                        })
                    }
                },
                None => serde_json::json!({
                    "available": false,
                    "reason": "original_source_not_retained",
                    "message": "The original uploaded source bytes were not retained for this project; export the regenerated Project XML copy instead."
                }),
            };
            return Ok(Json(payload).into_response());
        }
        "original" => {
            let Some(record) = retained_source.as_ref() else {
                return Ok((
                    StatusCode::NOT_FOUND,
                    Json(serde_json::json!({
                        "error": "original_source_not_retained",
                        "format": "original",
                        "retained_source_available": false,
                        "message": "The original uploaded source bytes were not retained for this project; export the regenerated Project XML copy instead."
                    })),
                )
                    .into_response());
            };
            let bytes = match record.decode_bytes() {
                Ok(bytes) => bytes,
                Err(error) => {
                    log::warn!(
                        "retained project source integrity failure project={project_id}: {error}"
                    );
                    return Ok((
                        StatusCode::CONFLICT,
                        Json(serde_json::json!({
                            "error": "retained_source_corrupt",
                            "format": "original",
                            "retained_source_available": false,
                            "message": "The retained original source failed integrity verification and will not be served; export the regenerated Project XML copy instead."
                        })),
                    )
                        .into_response());
                }
            };
            let filename = if record.filename.trim().is_empty() {
                format!(
                    "{}.{}",
                    base,
                    extension_for_source_kind(&record.source_kind)
                )
            } else {
                record.filename.clone()
            };
            let content_type = if record.content_type.trim().is_empty() {
                canonical_content_type(&record.source_kind)
            } else {
                record.content_type.as_str()
            };
            return Ok(download_bytes_response(
                content_type,
                &filename,
                bytes,
                Some(("x-gb-export-format", "original-retained-source")),
            ));
        }
        "preserved" | "preserved_xml" | "preserved-xml" => {
            const FALLBACK: &str = "Export Project XML (format=xml) instead; it is regenerated from the project model and is not byte-for-byte preserved.";
            let Some(record) = retained_source.as_ref() else {
                return Ok((
                    StatusCode::NOT_FOUND,
                    Json(serde_json::json!({
                        "error": "preserved_xml_unavailable",
                        "code": "byte_preserving_rename_unavailable",
                        "reason": "missing_source",
                        "fallback_format": "xml",
                        "fallback_is_regenerated": true,
                        "message": "No retained Project XML source exists for this project. Export Project XML (format=xml) instead; it is regenerated from the project model and is not byte-for-byte preserved."
                    })),
                )
                    .into_response());
            };
            if record.source_kind != "ms_project_xml" {
                return Ok((
                    StatusCode::CONFLICT,
                    Json(serde_json::json!({
                        "error": "preserved_xml_unavailable",
                        "code": "byte_preserving_rename_unavailable",
                        "reason": "unsupported_source_kind",
                        "fallback_format": "xml",
                        "fallback_is_regenerated": true,
                        "message": format!(
                            "The retained source is {} rather than standalone Project XML, so no byte-preserving candidate exists. {}",
                            record.source_kind, FALLBACK
                        )
                    })),
                )
                    .into_response());
            }
            let Some(candidate) = record.candidate.as_ref() else {
                return Ok((
                    StatusCode::NOT_FOUND,
                    Json(serde_json::json!({
                        "error": "preserved_xml_unavailable",
                        "code": "preserved_xml_missing",
                        "reason": "no_preserved_candidate",
                        "fallback_format": "xml",
                        "fallback_is_regenerated": true,
                        "message": "No byte-preserving XML rename candidate exists for this project yet. Export Project XML (format=xml) instead; it is regenerated from the project model and is not byte-for-byte preserved."
                    })),
                )
                    .into_response());
            };
            let bytes = match candidate.decode_bytes() {
                Ok(bytes) => bytes,
                Err(error) => {
                    log::warn!(
                        "retained project candidate integrity failure project={project_id}: {error}"
                    );
                    return Ok((
                        StatusCode::CONFLICT,
                        Json(serde_json::json!({
                            "error": "retained_source_corrupt",
                            "code": "retained_source_corrupt",
                            "reason": "retained_source_corrupt",
                            "fallback_format": "xml",
                            "fallback_is_regenerated": true,
                            "message": "The retained Project XML candidate failed integrity verification and will not be served. Export Project XML (format=xml) instead; it is regenerated from the project model.",
                        })),
                    )
                        .into_response());
                }
            };
            if candidate.revision != project.revision {
                return Ok((
                    StatusCode::CONFLICT,
                    Json(serde_json::json!({
                        "error": "preserved_xml_unavailable",
                        "code": "xml_source_stale",
                        "reason": "stale_source",
                        "project_revision": project.revision,
                        "source_revision": candidate.revision,
                        "fallback_format": "xml",
                        "fallback_is_regenerated": true,
                        "message": "The byte-preserving Project XML candidate is stale for the current project revision. Export Project XML (format=xml) instead; it is regenerated from the project model and is not byte-for-byte preserved."
                    })),
                )
                    .into_response());
            }
            let filename = if record.filename.trim().is_empty() {
                format!(
                    "{}.{}",
                    base,
                    extension_for_source_kind(&record.source_kind)
                )
            } else {
                record.filename.clone()
            };
            let content_type = if record.content_type.trim().is_empty() {
                canonical_content_type(&record.source_kind)
            } else {
                record.content_type.as_str()
            };
            return Ok(download_bytes_response(
                content_type,
                &filename,
                bytes,
                Some(("x-gb-export-format", "ms-project-xml-preserved")),
            ));
        }
        "mpp-preflight" | "mpp_preflight" => {
            let source_present = query.source_present.unwrap_or(false) || retained_available;
            let preflight = export::mpp::mpp_save_preflight(
                &project,
                &tasks,
                &resources,
                source_present,
            );
            let payload = serde_json::to_value(&preflight).unwrap_or_else(|_| {
                serde_json::json!({
                    "error": "preflight_unavailable",
                    "message": "Could not encode the MPP save preflight; nothing was written."
                })
            });
            return Ok(Json(payload).into_response());
        }
        "mpp" => {
            let save_mode = query
                .save_mode
                .as_deref()
                .unwrap_or("copy")
                .to_lowercase();
            if save_mode != "copy" && save_mode != "overwrite" {
                return Err(bad_request(
                    "Unsupported MPP save mode (use save_mode=copy or save_mode=overwrite)",
                ));
            }
            let preflight = export::mpp::mpp_save_preflight(
                &project,
                &tasks,
                &resources,
                query.source_present.unwrap_or(false) || retained_available,
            );
            if save_mode == "overwrite" {
                if let Err(refusal) =
                    export::mpp::ensure_destructive_overwrite_allowed(&preflight)
                {
                    let payload = serde_json::json!({
                        "error": "destructive_overwrite_refused",
                        "format": "mpp",
                        "save_mode": "overwrite",
                        "message": refusal,
                        "source_bytes_preserved": true,
                        "preflight": preflight,
                    });
                    return Ok((StatusCode::CONFLICT, Json(payload)).into_response());
                }
            }
            if export::mpp::native_write_verified() {
                let generated = match export::mpp::export_mpp_copy(
                    project_id,
                    &project,
                    &tasks,
                    &resources,
                    &assignments,
                ) {
                    Ok(bytes) => bytes,
                    Err(error) => {
                        let payload =
                            serde_json::to_value(&error).unwrap_or(serde_json::Value::Null);
                        return Ok((StatusCode::NOT_IMPLEMENTED, Json(payload)).into_response());
                    }
                };
                if let Err(error) = export::mpp::validate_mpp_copy_output(
                    project_id,
                    None,
                    &generated,
                    true,
                ) {
                    let payload =
                        serde_json::to_value(&error).unwrap_or(serde_json::Value::Null);
                    return Ok((StatusCode::BAD_GATEWAY, Json(payload)).into_response());
                }
                if let Err(reason) =
                    export::read_native_mpp_independently(&generated)
                {
                    let payload = serde_json::json!({
                        "error": "not_native_mpp",
                        "format": "mpp",
                        "message": export::mpp::MPP_NATIVE_WRITE_REASON,
                        "reason": reason,
                        "source_bytes_preserved": true,
                    });
                    return Ok((StatusCode::BAD_GATEWAY, Json(payload)).into_response());
                }
                return Ok(download_bytes_response(
                    "application/vnd.ms-project",
                    &format!("{base}.mpp"),
                    generated,
                    Some(("x-gb-export-format", "ms-project-native-mpp")),
                ));
            }
            let error = export::mpp::MppWriteError::unsupported(project_id);
            let mut payload = serde_json::to_value(&error).unwrap_or_else(|_| {
                serde_json::json!({
                    "error": "unsupported_format",
                    "format": "mpp",
                    "read_supported": true,
                    "write_supported": false,
                    "message": export::mpp::MPP_NATIVE_WRITE_REASON
                })
            });
            if let Some(object) = payload.as_object_mut() {
                object.insert("save_mode".to_string(), serde_json::json!(save_mode));
                object.insert(
                    "unsupported_fields".to_string(),
                    serde_json::to_value(&preflight.unsupported_fields)
                        .unwrap_or(serde_json::Value::Null),
                );
                object.insert(
                    "affected_total".to_string(),
                    serde_json::json!(preflight.affected_total),
                );
                object.insert(
                    "source_bytes_preserved".to_string(),
                    serde_json::json!(preflight.source_bytes_preserved),
                );
                object.insert(
                    "preflight".to_string(),
                    serde_json::to_value(&preflight).unwrap_or(serde_json::Value::Null),
                );
            }
            return Ok((StatusCode::NOT_IMPLEMENTED, Json(payload)).into_response());
        }
        "xml" => {
            return Ok(xml_export_response(
                &project,
                &tasks,
                &resources,
                &assignments,
                &base,
                "ms-project-xml",
            ));
        }
        "mpp-legacy-xml" | "mpp_xml_v1" => {
            // Versioned transition for documented consumers that used the old
            // format=mpp XML fallback. The response says XML in both filename
            // and headers; it is never presented as a native .mpp file.
            return Ok(xml_export_response(
                &project,
                &tasks,
                &resources,
                &assignments,
                &base,
                "ms-project-xml-legacy-v1",
            ));
        }
        "csv" => {
            let body = export::export_csv(&project, &tasks);
            return Ok(download_response(
                "text/csv; charset=utf-8",
                &format!("{base}.csv"),
                body,
                None,
            ));
        }
        "milestone-report" | "executive-milestone-report" => {
            let report = crate::milestone_report::build_executive_milestone_report(
                &project, &tasks,
            );
            let body = crate::milestone_report::export_executive_milestone_report_markdown(
                &report,
            );
            return Ok(download_response(
                "text/markdown; charset=utf-8",
                &format!("{base}-milestone-report.md"),
                body,
                Some(("x-gb-export-format", "project-executive-milestone-report")),
            ));
        }
        "json" => {
            let body = export::export_json(&project, &tasks);
            return Ok(download_response(
                "application/json; charset=utf-8",
                &format!("{base}.json"),
                body,
                None,
            ));
        }
        "handover" => {
            let variance = crate::tracking::calculate_variance(
                &project,
                &tasks,
                &resources,
                &assignments,
                slot,
            )
            .map_err(|message| bad_request(&message))?;
            let body = export::export_handover_report(&project, &tasks, &assignments, &variance);
            return Ok(download_response(
                "text/markdown; charset=utf-8",
                &format!("{base}-handover.md"),
                body,
                Some(("x-gb-export-format", "project-handover-report")),
            ));
        }
        "earned-value-snapshot" | "evm-snapshot" => {
            let may_view_cost = user.is_admin()
                || project.owner_id == user.user_id
                || user.has_any_role(&[
                    botsecurity_auth::auth_api::types::Role::Moderator,
                    botsecurity_auth::auth_api::types::Role::Admin,
                    botsecurity_auth::auth_api::types::Role::SuperAdmin,
                    botsecurity_auth::auth_api::types::Role::Service,
                ]);
            if !may_view_cost {
                return Err(forbidden());
            }
            let report = crate::tracking::calculate_earned_value(
                &project,
                &tasks,
                &resources,
                &assignments,
                slot,
                "constant_cpi",
                None,
            );
            let snapshot = crate::reporting::build_reporting_snapshot(&project, &report, &[])
                .map_err(|message| bad_request(&message))?;
            let body = crate::reporting::export_reporting_snapshot_json(&snapshot)
                .map_err(|message| bad_request(&message))?;
            return Ok(download_response(
                "application/json; charset=utf-8",
                &format!("{base}-earned-value-snapshot.json"),
                body,
                Some(("x-gb-export-format", "project-earned-value-snapshot")),
            ));
        }
        _ => Err(bad_request(
            "Unsupported export format (use xml, csv, json, handover, milestone-report, earned-value-snapshot, or capabilities; native mpp requires a verified writer)",
        )),
    }
}
