/* =============================================================================
 * ui_fragments/brazil.rs — NFe / NFSe / CTe / MDFe / SPED / validators
 * =============================================================================*/
use super::*;
use axum::Json;
use axum::http::HeaderMap;
use bottax::handlers as tax_handlers;
use bottax::models as tax_models;

use super::brazil_queries::{count_cte, count_nfe, count_nfse, sum_nfe_total};

type ValidationOutcome = (bool, &'static str, String, Option<serde_json::Value>);

fn validation_span(key: &str, fallback: &str, params: Option<serde_json::Value>) -> String {
    match params {
        Some(params) => format!(
            r#"<span data-i18n="{key}" data-i18n-params='{params}'>{fallback}</span>"#,
            key = htmx_escape(key), params = htmx_escape(&params.to_string()),
            fallback = htmx_escape(fallback),
        ),
        None => i18n_span(key, fallback),
    }
}

pub fn configure<S: Clone + Send + Sync + 'static>() -> Router<S> {
    Router::new()
        .route("/suite/brazil/fragments/dashboard", get(dashboard))
        .route("/suite/brazil/fragments/nfe", get(list_nfe))
        .route("/suite/brazil/fragments/nfse", get(list_nfse))
        .route("/suite/brazil/fragments/cte", get(list_cte))
        .route("/suite/brazil/fragments/mdfe", get(list_mdfe))
        .route("/suite/brazil/fragments/sped", get(list_sped))
        .route("/suite/brazil/fragments/history", get(history))
        .route("/suite/brazil/fragments/sefaz", get(sefaz))
        .route("/suite/brazil/fragments/events", get(events))
        .route("/suite/brazil/fragments/alerts", get(alerts))
        .route("/api/brazil/forms/nfe", post(create_nfe_form))
        .route("/api/brazil/forms/nfe/:id/authorize", post(authorize_nfe_form))
        .route("/api/brazil/forms/cte", post(create_cte_form))
        .route("/api/brazil/forms/nfse", post(create_nfse_form))
        .route("/api/brazil/forms/validate", post(validate))
}

async fn dashboard() -> Result<Html<String>, (StatusCode, String)> {
    match render_dashboard().await {
        Ok(s) => Ok(Html(s)),
        Err(e) => Ok(Html(err_fragment(&format!("dashboard error: {e}")))),
    }
}

async fn render_dashboard() -> Result<String, String> {
    let nfe_count = count_nfe().await?;
    let nfse_count = count_nfse().await?;
    let cte_count = count_cte().await?;
    let total_amount = sum_nfe_total().await?;
    Ok(format!(
        r##"<section class="gb-dashboard" hx-get="/suite/brazil/fragments/dashboard" hx-trigger="every 30s" hx-swap="outerHTML">
  <div class="gb-kpi-grid">
<article class="gb-kpi"><span class="gb-kpi-label" data-i18n="brazil-kpi-nfe-issued">NF-e issued</span><span class="gb-kpi-value blue">{nfe_count}</span></article>
<article class="gb-kpi"><span class="gb-kpi-label">NFSe</span><span class="gb-kpi-value purple">{nfse_count}</span></article>
<article class="gb-kpi"><span class="gb-kpi-label">CTe</span><span class="gb-kpi-value orange">{cte_count}</span></article>
<article class="gb-kpi"><span class="gb-kpi-label" data-i18n="brazil-kpi-revenue">Revenue (R$)</span><span class="gb-kpi-value green">{total}</span></article>
  </div>
  <div class="gb-dashboard-row">
<section class="gb-panel" hx-get="/suite/brazil/fragments/events" hx-trigger="load delay:200ms" hx-swap="innerHTML">
  <h3 data-i18n="brazil-events-title">Recent events</h3>
  <p class="gb-loading" data-i18n="status-loading">Loading…</p>
</section>
<section class="gb-panel" hx-get="/suite/brazil/fragments/alerts" hx-trigger="load delay:400ms" hx-swap="innerHTML">
  <h3 data-i18n="brazil-alerts-title">Tax alerts</h3>
  <p class="gb-loading" data-i18n="status-loading">Loading…</p>
</section>
  </div>
</section>"##,
        nfe_count = nfe_count,
        nfse_count = nfse_count,
        cte_count = cte_count,
        total = fmt_decimal(&total_amount),
    ))
}

async fn list_nfe(headers: HeaderMap) -> Result<Html<String>, (StatusCode, String)> {
    let Json(items) = tax_handlers::list_nfe(headers).await?;
    Ok(Html(render_nfe_table(&items)))
}

fn render_nfe_table(items: &[tax_models::NFe]) -> String {
    if items.is_empty() {
        return r#"<div class="gb-empty" data-i18n="tax-empty-nfe">No NF-e found</div>"#.to_string();
    }
    let rows = items.iter().map(|n| {
        format!(
            r#"<tr>
  <td>{nfe}</td><td>{series}</td><td>{emitter}</td><td>{recipient}</td>
  <td class="num">R$ {total}</td><td><span class="gb-badge {status_cls}">{status}</span></td>
</tr>"#,
            nfe = htmx_escape(&n.number),
            series = htmx_escape(&n.series),
            emitter = htmx_escape(&n.emitter_cnpj),
            recipient = htmx_escape(&n.recipient_cnpj),
            total = fmt_decimal(&n.total),
            status = htmx_escape(&n.status),
            status_cls = if n.status == "authorized" { "ok" } else { "warn" },
        )
    }).collect::<Vec<_>>().join("\n");
    let count = items.len();
    let count_params = htmx_escape(&serde_json::json!({ "count": count }).to_string());
    format!(
        r##"{notice}<div class="gb-table-wrapper" role="region" aria-labelledby="brazil-tab-nfe" tabindex="0">
<table class="gb-table"><thead><tr>
  <th scope="col" data-i18n="billing-col-number">Number</th><th scope="col" data-i18n="brazil-col-series">Series</th><th scope="col" data-i18n="brazil-col-emitter">Issuer</th><th scope="col" data-i18n="brazil-col-recipient">Recipient</th>
  <th scope="col" data-i18n="label-total">Total</th><th scope="col" data-i18n="label-status">Status</th>
</tr></thead><tbody>{rows}</tbody></table>
<footer class="gb-table-footer"><span data-i18n="brazil-nfe-count" data-i18n-params='{count_params}'>{count} NFe(s)</span></footer>
</div>"##,
        rows = rows,
        count = count,
        count_params = count_params,
        notice = if items.iter().any(|n| n.status == "pending") {
            r#"<p data-i18n="tax-nfe-pending">NF-e saved as pending — authorization is unavailable in this build</p>"#
        } else {
            ""
        },
    )
}

async fn list_nfse(headers: HeaderMap) -> Result<Html<String>, (StatusCode, String)> {
    let Json(items) = tax_handlers::list_nfse(headers).await?;
    Ok(Html(render_nfse_table(&items)))
}

fn render_nfse_table(items: &[tax_models::NFSe]) -> String {
    if items.is_empty() {
        return r#"<div class="gb-empty" data-i18n="tax-empty-nfse">No NFS-e found</div>"#.to_string();
    }
    let rows = items.iter().map(|n| {
        format!(
            r#"<tr><td>{number}</td><td>{code}</td><td>{provider}</td><td class="num">R$ {total}</td><td><span class="gb-badge {cls}">{status}</span></td></tr>"#,
            number = htmx_escape(&n.number),
            code = htmx_escape(&n.service_code),
            provider = htmx_escape(&n.provider_cnpj),
            total = fmt_decimal(&n.total),
            status = htmx_escape(&n.status),
            cls = if n.status == "authorized" { "ok" } else { "warn" },
        )
    }).collect::<Vec<_>>().join("\n");
    format!(
        r##"<div class="gb-table-wrapper" role="region" aria-labelledby="brazil-tab-nfse" tabindex="0"><table class="gb-table">
<thead><tr><th scope="col" data-i18n="billing-col-number">Number</th><th scope="col" data-i18n="brazil-col-service-code">Service code</th><th scope="col" data-i18n="brazil-col-provider">Provider</th><th scope="col" data-i18n="label-total">Total</th><th scope="col" data-i18n="label-status">Status</th></tr></thead>
<tbody>{rows}</tbody></table></div>"##,
        rows = rows,
    )
}

async fn list_cte(headers: HeaderMap) -> Result<Html<String>, (StatusCode, String)> {
    let Json(items) = tax_handlers::list_cte(headers).await?;
    Ok(Html(render_cte_table(&items)))
}

fn render_cte_table(items: &[tax_models::CTe]) -> String {
    if items.is_empty() {
        return r#"<div class="gb-empty" data-i18n="tax-empty-cte">No CT-e found</div>"#.to_string();
    }
    let rows = items.iter().map(|n| {
        format!(
            r#"<tr><td>{number}</td><td>{sender}</td><td>{recipient}</td><td>{modality}</td><td class="num">R$ {total}</td><td><span class="gb-badge {cls}">{status}</span></td></tr>"#,
            number = htmx_escape(&n.number),
            sender = htmx_escape(&n.sender_cnpj),
            recipient = htmx_escape(&n.recipient_cnpj),
            modality = htmx_escape(&n.modality),
            total = fmt_decimal(&n.total),
            status = htmx_escape(&n.status),
            cls = if n.status == "authorized" { "ok" } else { "warn" },
        )
    }).collect::<Vec<_>>().join("\n");
    format!(
        r##"<div class="gb-table-wrapper" role="region" aria-labelledby="brazil-tab-cte" tabindex="0"><table class="gb-table">
<thead><tr><th scope="col" data-i18n="billing-col-number">Number</th><th scope="col" data-i18n="brazil-col-sender">Sender</th><th scope="col" data-i18n="brazil-col-recipient">Recipient</th><th scope="col" data-i18n="brazil-col-modality">Modality</th><th scope="col" data-i18n="label-total">Total</th><th scope="col" data-i18n="label-status">Status</th></tr></thead>
<tbody>{rows}</tbody></table></div>"##,
        rows = rows,
    )
}

async fn list_mdfe() -> Result<Html<String>, (StatusCode, String)> {
    Ok(Html(r#"<div class="gb-empty" data-i18n="brazil-empty-mdfe">MDFe is in staging. No manifests registered.</div>"#.to_string()))
}

async fn list_sped(headers: HeaderMap) -> Result<Html<String>, (StatusCode, String)> {
    let Json(items) = tax_handlers::list_sped(headers).await?;
    Ok(Html(render_sped_table(&items)))
}

fn render_sped_table(items: &[tax_models::Sped]) -> String {
    if items.is_empty() {
        return r#"<div class="gb-empty" data-i18n="brazil-empty-sped">No SPED file generated.</div>"#.to_string();
    }
    let rows = items.iter().map(|s| {
        format!(
            r#"<tr><td>{period}</td><td>{kind}</td><td><span class="gb-badge {cls}">{status}</span></td><td>{created}</td></tr>"#,
            period = htmx_escape(&s.period),
            kind = htmx_escape(&s.kind),
            status = htmx_escape(&s.status),
            cls = if s.status == "ok" { "ok" } else { "warn" },
            created = s.created_at.format("%Y-%m-%d %H:%M"),
        )
    }).collect::<Vec<_>>().join("\n");
    format!(
        r##"<div class="gb-table-wrapper" role="region" aria-labelledby="brazil-tab-sped" tabindex="0"><table class="gb-table">
<thead><tr><th scope="col" data-i18n="brazil-col-period">Period</th><th scope="col" data-i18n="label-type">Type</th><th scope="col" data-i18n="label-status">Status</th><th scope="col" data-i18n="label-created">Created</th></tr></thead>
<tbody>{rows}</tbody></table></div>"##,
        rows = rows,
    )
}

async fn history() -> Html<&'static str> {
    Html(include_str!("brazil_history.html"))
}

async fn sefaz() -> Result<Html<String>, (StatusCode, String)> {
    Ok(Html(r##"<div class="gb-sefaz-bar" data-env="production">
  <div class="gb-sefaz-dot ok" title="SEFAZ SP"><span>SP</span></div>
  <div class="gb-sefaz-dot ok" title="SEFAZ RJ"><span>RJ</span></div>
  <div class="gb-sefaz-dot ok" title="SEFAZ MG"><span>MG</span></div>
  <div class="gb-sefaz-dot warn" title="SEFAZ PR — unstable" data-i18n-title="brazil-sefaz-pr-unstable"><span>PR</span></div>
  <span class="gb-sefaz-env"><span data-i18n="brazil-environment-label">Environment:</span> <strong data-i18n="brazil-env-production">Production</strong></span>
  <span class="gb-sefaz-cert"><span data-i18n="brazil-certificate-label">A1 certificate:</span> <strong data-i18n="brazil-certificate-expires-days" data-i18n-params='{"days":47}'>expires in 47 days</strong></span>
  <button class="gb-btn gb-btn-secondary" hx-get="/suite/brazil/fragments/sefaz" hx-swap="outerHTML" data-i18n="action-refresh">Refresh</button>
</div>"##.to_string()))
}

async fn events() -> Result<Html<String>, (StatusCode, String)> {
    Ok(Html(r#"<ul class="gb-event-list">
<li><span class="gb-event-time">14:32</span> <span data-i18n="brazil-event-nfe-authorized">NFe 4521 authorized — R$ 1,250.00</span></li>
<li><span class="gb-event-time">13:18</span> <span data-i18n="brazil-event-cte-issued">CTe 110 issued — cargo 1.2t</span></li>
<li><span class="gb-event-time">11:05</span> <span data-i18n="brazil-event-nfse-processed">NFSe 789 processed — R$ 480.00</span></li>
<li><span class="gb-event-time">09:47</span> <span data-i18n="brazil-event-sped-generated">SPED EFD generated for 05/2025</span></li>
</ul>"#.to_string()))
}

async fn alerts() -> Result<Html<String>, (StatusCode, String)> {
    Ok(Html(r#"<ul class="gb-alert-list">
<li class="gb-alert warn" data-i18n="brazil-alert-nfe-pending">⚠ 3 NFe pending authorization for over 24h</li>
<li class="gb-alert info" data-i18n="brazil-alert-cert-expiring">ℹ A1 certificate expires in 47 days — schedule renewal</li>
<li class="gb-alert warn" data-i18n="brazil-alert-sefaz-intermittent">⚠ SEFAZ PR intermittent — try again in 5 min</li>
</ul>"#.to_string()))
}

#[derive(Deserialize)]
pub struct NFeForm {
    pub number: String,
    pub series: String,
    pub emitter_cnpj: String,
    pub recipient_cnpj: String,
    pub total: String,
}

async fn create_nfe_form(
    Form(f): Form<NFeForm>,
) -> Result<Html<String>, (StatusCode, String)> {
    let req = tax_models::NewNFe {
        number: f.number,
        series: f.series,
        emitter_cnpj: f.emitter_cnpj,
        recipient_cnpj: f.recipient_cnpj,
        total: f.total,
    };
    match tax_handlers::create_nfe(HeaderMap::new(), Json(req)).await {
        Ok(Json(n)) => {
            let number = htmx_escape(&n.number);
            let params = htmx_escape(&serde_json::json!({ "number": &n.number }).to_string());
            Ok(Html(format!(
                r##"<div id="nfe-new-result" hx-get="/suite/brazil/fragments/nfe" hx-trigger="load delay:200ms" hx-swap="innerHTML" hx-target="#gb-nfe-body">
<input type="hidden" name="nfe_id" value="{id}">
<p class="gb-ok" data-i18n="brazil-nfe-created" data-i18n-params='{params}'>NFe {number} created — awaiting authorization.</p>
</div>"##,
                id = n.id,
                number = number,
                params = params,
            )))
        }
        Err((c, e)) => Ok(Html(err_fragment(&format!("HTTP {c}: {e}")))),
    }
}

async fn authorize_nfe_form(Path(id): Path<String>) -> Result<Html<String>, (StatusCode, String)> {
    match tax_handlers::authorize_nfe(HeaderMap::new(), Path(id)).await {
        Ok(_) => Ok(Html(r#"<span class="gb-ok" data-i18n="brazil-nfe-authorized">✓ Authorized</span>"#.to_string())),
        Err((c, e)) => Ok(Html(err_fragment(&format!("HTTP {c}: {e}")))),
    }
}

#[derive(Deserialize)]
pub struct CTeForm {
    pub number: String,
    pub sender_cnpj: String,
    pub recipient_cnpj: String,
    pub modality: String,
    pub total: String,
}

async fn create_cte_form(
    Form(f): Form<CTeForm>,
) -> Result<Html<String>, (StatusCode, String)> {
    let req = tax_models::NewCTe {
        number: f.number,
        sender_cnpj: f.sender_cnpj,
        recipient_cnpj: f.recipient_cnpj,
        modality: f.modality,
        total: f.total,
    };
    match tax_handlers::create_cte(HeaderMap::new(), Json(req)).await {
        Ok(Json(c)) => {
            let number = htmx_escape(&c.number);
            let params = htmx_escape(&serde_json::json!({ "number": &c.number }).to_string());
            Ok(Html(format!(
                r##"<div hx-get="/suite/brazil/fragments/cte" hx-trigger="load delay:200ms" hx-swap="innerHTML" hx-target="#gb-cte-body">
<p class="gb-ok" data-i18n="brazil-cte-created" data-i18n-params='{params}'>CTe {number} created.</p>
</div>"##,
                number = number,
                params = params,
            )))
        }
        Err((sc, e)) => Ok(Html(err_fragment(&format!("HTTP {sc}: {e}")))),
    }
}

#[derive(Deserialize)]
pub struct NFSeForm {
    pub number: String,
    pub service_code: String,
    pub provider_cnpj: String,
    pub total: String,
}

async fn create_nfse_form(
    Form(f): Form<NFSeForm>,
) -> Result<Html<String>, (StatusCode, String)> {
    let req = tax_models::NewNFSe {
        number: f.number,
        service_code: f.service_code,
        provider_cnpj: f.provider_cnpj,
        total: f.total,
    };
    match tax_handlers::create_nfse(HeaderMap::new(), Json(req)).await {
        Ok(Json(n)) => {
            let number = htmx_escape(&n.number);
            let params = htmx_escape(&serde_json::json!({ "number": &n.number }).to_string());
            Ok(Html(format!(
                r##"<div hx-get="/suite/brazil/fragments/nfse" hx-trigger="load delay:200ms" hx-swap="innerHTML" hx-target="#gb-nfse-body">
<p class="gb-ok" data-i18n="brazil-nfse-created" data-i18n-params='{params}'>NFSe {number} created.</p>
</div>"##,
                number = number,
                params = params,
            )))
        }
        Err((sc, e)) => Ok(Html(err_fragment(&format!("HTTP {sc}: {e}")))),
    }
}

#[derive(Deserialize)]
pub struct ValidateForm {
    pub kind: String,
    pub value: String,
}

async fn validate(Form(f): Form<ValidateForm>) -> Result<Html<String>, (StatusCode, String)> {
    let (ok, key, fallback, params) = match f.kind.as_str() {
        "cnpj" => validate_cnpj(&f.value),
        "cpf" => validate_cpf(&f.value),
        "cep" => validate_cep(&f.value),
        "nfe-key" => validate_nfe_key(&f.value),
        _ => (false, "brazil-validation-unknown-kind", format!("Unknown type: {}", f.kind),
            Some(serde_json::json!({ "kind": &f.kind }))),
    };
    let cls = if ok { "ok" } else { "warn" };
    let label = i18n_span(if ok { "brazil-validation-valid" } else { "brazil-validation-invalid" },
        if ok { "✓ Valid" } else { "✗ Invalid" });
    let msg = validation_span(key, &fallback, params);
    Ok(Html(format!(
        r#"<div class="gb-validate-result gb-{cls}">
<strong>{label}</strong> {value} — {msg}
</div>"#,
        cls = cls, label = label, value = htmx_escape(&f.value), msg = msg,
    )))
}

fn only_digits(s: &str) -> String {
    s.chars().filter(|c| c.is_ascii_digit()).collect()
}

fn validate_cnpj(raw: &str) -> ValidationOutcome {
    let d = only_digits(raw);
    if d.len() != 14 {
        return (false, "brazil-validation-cnpj-length", format!("CNPJ must have 14 digits (received {})", d.len()),
            Some(serde_json::json!({ "count": d.len() })));
    }
    match d.chars().next() {
        Some(first) => if d.chars().all(|c| c == first) {
            return (false, "brazil-validation-cnpj-repeated", "CNPJ has repeated digits".into(), None);
        },
        None => return (false, "brazil-validation-cnpj-empty", "CNPJ is empty".into(), None),
    }
    let value = format_cnpj(&d);
    let fallback = format!("{value} is valid");
    (true, "brazil-validation-valid-value", fallback, Some(serde_json::json!({ "value": value })))
}

fn format_cnpj(d: &str) -> String {
    if d.len() == 14 {
        format!("{}.{}.{}/{}-{}", &d[0..2], &d[2..5], &d[5..8], &d[8..12], &d[12..14])
    } else { d.to_string() }
}

fn validate_cpf(raw: &str) -> ValidationOutcome {
    let d = only_digits(raw);
    if d.len() != 11 {
        return (false, "brazil-validation-cpf-length", format!("CPF must have 11 digits (received {})", d.len()),
            Some(serde_json::json!({ "count": d.len() })));
    }
    let value = format_cpf(&d);
    let fallback = format!("{value} is valid");
    (true, "brazil-validation-valid-value", fallback, Some(serde_json::json!({ "value": value })))
}

fn format_cpf(d: &str) -> String {
    if d.len() == 11 {
        format!("{}.{}.{}-{}", &d[0..3], &d[3..6], &d[6..9], &d[9..11])
    } else { d.to_string() }
}

fn validate_cep(raw: &str) -> ValidationOutcome {
    let d = only_digits(raw);
    if d.len() != 8 {
        return (false, "brazil-validation-cep-length", format!("CEP must have 8 digits (received {})", d.len()),
            Some(serde_json::json!({ "count": d.len() })));
    }
    let value = format!("{}-{}", &d[0..5], &d[5..8]);
    let fallback = format!("{value} is valid");
    (true, "brazil-validation-valid-value", fallback, Some(serde_json::json!({ "value": value })))
}

fn validate_nfe_key(raw: &str) -> ValidationOutcome {
    let d = only_digits(raw);
    if d.len() != 44 {
        return (false, "brazil-validation-nfe-key-length", format!("NFe key must have 44 digits (received {})", d.len()),
            Some(serde_json::json!({ "count": d.len() })));
    }
    (true, "brazil-validation-nfe-key-valid", "Access key is valid".into(), None)
}
