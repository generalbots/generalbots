use chrono::{DateTime, NaiveDate, Utc};
use serde_json::Value;
use uuid::Uuid;

#[path = "database_test.rs"]
mod database_test;

use super::builders::{
    build_account, build_activity, build_attachment, build_deal, build_link,
    build_metadata, build_plans, clean_currency, deal_state, finite_amount,
    historical_timestamp, timeline_description, timeline_subject,
};
use super::{
    archived_bucket, is_confidential, normalize_path, path_parts, plan, sample_request,
    valid_bucket, HistoricalDocument, HistoricalImportRequest, ImportMode, Plan,
    ScopeContext,
};

fn now() -> DateTime<Utc> {
    DateTime::<Utc>::from_timestamp(1_700_000_000, 0).unwrap_or_else(Utc::now)
}

fn doc(path: &str, confidentiality: Option<&str>, status: Option<&str>) -> HistoricalDocument {
    HistoricalDocument {
        path: path.to_string(),
        mime: Some("application/pdf".to_string()),
        size: Some(2048),
        author: Some("ana@example.test".to_string()),
        date: NaiveDate::from_ymd_opt(2020, 2, 3),
        version: Some("1.2".to_string()),
        confidentiality: confidentiality.map(str::to_string),
        summary: Some("Historical summary".to_string()),
        client: None,
        year: None,
        kind: None,
        amount: Some(1200.5),
        currency: Some("brl".to_string()),
        services: Some("Advisory".to_string()),
        segment: Some("enterprise".to_string()),
        status: status.map(str::to_string),
        lost_reason: None,
    }
}

fn request(mode: ImportMode, files: Vec<HistoricalDocument>) -> HistoricalImportRequest {
    HistoricalImportRequest {
        mode,
        files,
        archive_bucket: Some("gbarchive".to_string()),
    }
}

fn sample_plan(branch_id: Uuid) -> (ScopeContext, Plan) {
    let sample = sample_request().expect("sample fixture parses");
    let (_, plans) = build_plans(branch_id, &sample);
    let plan = plans.first().cloned().expect("sample has at least one plan");
    let ctx = ScopeContext {
        branch_id,
        tenant_org_id: Uuid::from_u128(900),
        bot_id: Uuid::from_u128(901),
    };
    (ctx, plan)
}

#[test]
fn missing_amount_and_date_are_flagged_and_not_replaced_with_import_values() {
    let (ctx, _) = sample_plan(Uuid::from_u128(44));
    let mut file = doc("Clients/Acme/Proposals/2020/sample.pdf", None, Some("won"));
    file.amount = None;
    file.date = None;
    let req = request(ImportMode::DryRun, vec![file]);
    let (report, plans) = build_plans(ctx.branch_id, &req);
    assert_eq!(report.proposals.len(), 1);
    assert!(report.proposals[0].needs_review);
    assert_eq!(report.proposals[0].account, "Acme");
    let deal = build_deal(ctx, &plans[0], Uuid::from_u128(45), "gbarchive", now());
    assert_eq!(deal.title.as_ref(), Some(&report.proposals[0].deal));
    assert!(deal.closed_at.is_none());
    assert!(deal.value.is_none());
}

#[test]
fn normalizes_paths_for_idempotency() {
    assert_eq!(
        normalize_path("/Clients//Acme/./Proposals/2019/a.pdf"),
        "Clients/Acme/Proposals/2019/a.pdf"
    );
    assert_eq!(normalize_path(" Clients / Acme /Proposals/2019/a.pdf "), "Clients/Acme/Proposals/2019/a.pdf");
}

#[test]
fn dry_run_reports_unmatched_duplicates_and_sensitive_files() {
    let request = request(
        ImportMode::DryRun,
        vec![
            doc(
                "Clients/Acme/Proposals/2019/a.pdf",
                Some("confidential"),
                None,
            ),
            doc("Clients/Acme/Proposals/2019/a.pdf", None, None),
            doc("Corporate/Legal/a.pdf", None, None),
        ],
    );
    let report = plan(Uuid::nil(), &request);
    assert_eq!(report.planned, 0);
    assert_eq!(
        report.duplicates,
        vec!["Clients/Acme/Proposals/2019/a.pdf"]
    );
    assert_eq!(report.unmatched, vec!["Corporate/Legal/a.pdf"]);
    assert_eq!(
        report.sensitive,
        vec!["Clients/Acme/Proposals/2019/a.pdf"]
    );
}

#[test]
fn restricted_folders_take_priority_over_layout_and_metadata() {
    let paths = ["Clients/Acme/Confidential/payroll.pdf", "Clients/Acme/Proposals/PRIVATE/file.pdf"];
    let inventory = request(ImportMode::DryRun, paths.iter()
        .map(|path| doc(path, Some("internal"), None)).collect());
    let report = plan(Uuid::nil(), &inventory);
    assert_eq!(report.sensitive, paths);
    assert!(report.unmatched.is_empty());
    assert_eq!(report.planned, 0);
}

#[test]
fn path_metadata_infers_contract_year_and_account() {
    assert_eq!(
        path_parts("Clients/Acme/Contracts/2022/master.pdf"),
        Some(("Acme".into(), Some(2022), "contract".into()))
    );
    assert_eq!(
        path_parts("Clients/Acme/Proposals/notes.pdf"),
        Some(("Acme".into(), None, "proposal".into()))
    );
    assert_eq!(path_parts("Corporate/Legal/a.pdf"), None);
    assert_eq!(path_parts("Clients//Proposals/2019/a.pdf"), None);
}

#[test]
fn metadata_overrides_path_inference_and_sensitive_flags_are_explicit() {
    let mut document = doc(
        "Clients/PathClient/Proposals/2019/a.pdf",
        Some("Restricted"),
        Some("won"),
    );
    document.client = Some("  Explicit Client  ".to_string());
    document.kind = Some("Contracts".to_string());
    document.year = Some(2021);
    let mut inventory = request(ImportMode::Apply, vec![document.clone()]);
    let (restricted, rows) = build_plans(Uuid::from_u128(1), &inventory);
    assert!(rows.is_empty());
    assert_eq!(restricted.sensitive, vec!["Clients/PathClient/Proposals/2019/a.pdf"]);
    document.confidentiality = Some("internal".to_string());
    inventory.files.insert(0, document.clone());
    assert!(build_plans(Uuid::from_u128(1), &inventory).1.is_empty());
    let request = request(ImportMode::DryRun, vec![document]);
    let (report, plans) = build_plans(Uuid::from_u128(1), &request);
    assert_eq!(report.planned, 1);
    assert!(report.sensitive.is_empty());
    let plan = plans.first().expect("plan built");
    assert_eq!(plan.account, "Explicit Client");
    assert_eq!(plan.kind, "contract");
    assert_eq!(plan.year, Some(2021));
    assert!(!plan.confidential);
    let secret = HistoricalDocument {
        confidentiality: Some(" secret ".to_string()),
        ..doc("Clients/Acme/Proposals/2019/a.pdf", None, None)
    };
    assert!(is_confidential(&secret));
}

#[test]
fn deterministic_keys_are_tenant_and_branch_scoped() {
    let request = request(
        ImportMode::DryRun,
        vec![doc("Clients/Acme/Proposals/2019/a.pdf", None, None)],
    );
    let branch_a = Uuid::from_u128(10);
    let branch_b = Uuid::from_u128(11);
    let (_, plans_a) = build_plans(branch_a, &request);
    let (_, plans_a_again) = build_plans(branch_a, &request);
    let (_, plans_b) = build_plans(branch_b, &request);
    let first = plans_a.first().expect("plan a");
    let again = plans_a_again.first().expect("plan a again");
    let other = plans_b.first().expect("plan b");
    assert_eq!(first.key, again.key);
    assert_ne!(first.key, other.key);
    let ctx_a = ScopeContext {
        branch_id: branch_a,
        tenant_org_id: Uuid::from_u128(100),
        bot_id: Uuid::from_u128(200),
    };
    let ctx_b = ScopeContext {
        branch_id: branch_b,
        tenant_org_id: Uuid::from_u128(101),
        bot_id: Uuid::from_u128(201),
    };
    let deal_a = build_deal(ctx_a, first, Uuid::from_u128(5), "gbarchive", now());
    let deal_a_again = build_deal(ctx_a, again, Uuid::from_u128(5), "gbarchive", now());
    let deal_b = build_deal(ctx_b, other, Uuid::from_u128(5), "gbarchive", now());
    assert_eq!(deal_a.id, deal_a_again.id);
    assert_ne!(deal_a.id, deal_b.id);
}

#[test]
fn sample_fixture_is_deterministic_and_covers_proposals_and_contracts() {
    let sample = sample_request().expect("sample fixture parses");
    assert_eq!(sample.mode, ImportMode::DryRun);
    assert!(sample
        .files
        .iter()
        .any(|file| file.kind.as_deref() == Some("proposal")));
    assert!(sample
        .files
        .iter()
        .any(|file| file.kind.as_deref() == Some("contract")));
    let branch = Uuid::from_u128(42);
    let first = plan(branch, &sample);
    let second = plan(branch, &sample);
    assert_eq!(first.scanned, sample.files.len());
    assert_eq!(first.planned, sample.files.len() - 1);
    assert_eq!(first.planned, second.planned);
    assert_eq!(first.unmatched, second.unmatched);
    assert!(first.duplicates.is_empty());
    assert_eq!(first.sensitive, vec!["Clients/Northwind/Contracts/2021/2021-01-master-services.pdf"]);
}

#[test]
fn metadata_and_timeline_include_document_path_and_archive_bucket() {
    let (ctx, plan) = sample_plan(Uuid::from_u128(43));
    let metadata = build_metadata(&plan, "gbarchive");
    assert_eq!(metadata["historical_import"], Value::Bool(true));
    assert_eq!(
        metadata["original_path"].as_str(),
        Some(plan.document.path.as_str())
    );
    assert_eq!(metadata["archive_bucket"].as_str(), Some("gbarchive"));
    assert_eq!(metadata["archive_path"].as_str(), Some(plan.path.as_str()));
    assert_eq!(metadata["version"].as_str(), Some("2.0"));
    assert_eq!(metadata["services"].as_str(), Some("ERP rollout, training"));
    assert_eq!(metadata["currency"].as_str(), Some("USD"));
    assert_eq!(metadata["confidential"], Value::Bool(false));
    let account = build_account(ctx, &plan.account, now());
    assert_eq!(account.org_id, ctx.branch_id);
    assert_eq!(account.branch_id, ctx.branch_id);
    assert_eq!(account.name, "Northwind");
    let deal = build_deal(ctx, &plan, account.id, "gbarchive", now());
    assert_eq!(deal.org_id, ctx.branch_id);
    assert_eq!(deal.branch_id, ctx.branch_id);
    assert_eq!(deal.stage.as_deref(), Some("lost"));
    assert_eq!(deal.won, Some(false));
    assert_eq!(deal.closed_at, historical_timestamp(plan.document.date));
    assert_eq!(deal.actual_close_date, plan.document.date);
    assert_eq!(deal.period, Some(2019));
    assert_eq!(deal.value, Some(48000.0));
    assert_eq!(deal.currency.as_deref(), Some("USD"));
    assert_eq!(deal.lost_reason.as_deref(), Some("price"));
    assert!(deal.custom_fields.is_some());
    let attachment = build_attachment(ctx.branch_id, deal.id, &plan, "gbarchive");
    assert_eq!(attachment.bucket, "gbarchive");
    assert_eq!(attachment.object_key, plan.path);
    assert_eq!(attachment.name, "2019-03-enterprise-suite.pdf");
    assert_eq!(attachment.uploaded_by, "ana@northwind.example");
    let link = build_link(ctx, &plan, deal.id, attachment.id, now());
    assert_eq!(link.org_id, ctx.branch_id);
    assert_eq!(link.branch_id, ctx.branch_id);
    assert_eq!(link.relation, "historical_source");
    assert_eq!(link.from_id, deal.id);
    assert_eq!(link.to_id, attachment.id);
    let activity = build_activity(ctx, &plan, account.id, deal.id, "gbarchive", now());
    assert_eq!(activity.activity_type, "historical_import");
    assert_eq!(activity.org_id, ctx.tenant_org_id);
    assert_eq!(activity.branch_id, ctx.branch_id);
    assert_eq!(activity.opportunity_id, None);
    assert_eq!(activity.account_id, Some(account.id));
    assert!(activity.description.as_deref().unwrap_or_default().contains(&deal.id.to_string()));
    assert_eq!(activity.due_date, historical_timestamp(plan.document.date));
    let subject = timeline_subject(&plan);
    assert!(subject.starts_with("Imported proposal"));
    let description = timeline_description(&plan, "gbarchive");
    assert!(description.contains("Enterprise suite proposal"));
    assert!(description.contains("Archive: gbarchive/Clients/Northwind/Proposals/2019"));
}

#[test]
fn status_mapping_and_sanitizers_cover_historical_variants() {
    assert_eq!(deal_state(Some(" Signed ")), ("won", Some(true)));
    assert_eq!(deal_state(Some("declined")), ("lost", Some(false)));
    assert_eq!(deal_state(Some("open")), ("proposal", None));
    assert_eq!(deal_state(None), ("proposal", None));
    assert_eq!(clean_currency(Some(" brl ")).as_deref(), Some("BRL"));
    assert_eq!(clean_currency(Some("")), None);
    assert_eq!(finite_amount(Some(f64::NAN)), None);
    assert_eq!(finite_amount(Some(10.0)), Some(10.0));
    assert_eq!(archived_bucket(None).ok(), Some("gbarchive"));
    assert_eq!(archived_bucket(Some("archive-1")).ok(), Some("archive-1"));
    assert!(archived_bucket(Some("  ")).is_err());
    assert!(valid_bucket("gbarchive"));
    assert!(!valid_bucket("../bad"));
    assert!(!valid_bucket(&"a".repeat(121)));
}
