use super::{html_escape, t, tf, Lang};
use axum::extract::Query;
use axum::http::HeaderMap;
use axum::response::Html;
use axum::Json;
use botuifragments::ui_fragments::form_field;
use std::collections::HashMap;

/// htmx posts these modal forms as JSON (`hx-ext="json-enc"`), while the
/// handlers were reading a URL-encoded `Form` — every field (including the
/// sheet id) was dropped. Normalize both shapes into the string map below.
fn merge_json_body(params: &mut HashMap<String, String>, body: Option<Json<serde_json::Value>>) {
    let Some(Json(value)) = body else { return };
    let Some(object) = value.as_object() else {
        return;
    };
    for (key, item) in object {
        if let Some(text) = item.as_str() {
            params.insert(key.clone(), text.to_string());
        } else if !item.is_null() {
            params.insert(key.clone(), item.to_string());
        }
    }
}

pub async fn handle_share_form(
    headers: HeaderMap,
    Query(query): Query<HashMap<String, String>>,
    body: Option<Json<serde_json::Value>>,
) -> Html<String> {
    let lang = Lang::from_headers(&headers);
    let mut params = query;
    merge_json_body(&mut params, body);
    let sheet_id = params.get("id").cloned().unwrap_or_else(String::new);
    let action = params
        .get("action")
        .cloned()
        .unwrap_or_else(|| "share".to_string());
    if action == "delete_named" {
        let name = params.get("name").cloned().unwrap_or_else(String::new);
        let escaped_name = html_escape(&name);
        return Html(format!(
            r##"<div class="ss-toast" style="padding:12px;background:#7f1d1d;color:#fecaca;border-radius:6px;">{}</div>"##,
            tf(lang, "form.share.removed", &[("name", &escaped_name)])
        ));
    }
    Html(format!(
        r##"<form class="ss-form" id="share-form" hx-post="/api/sheet/share" hx-vals='{{"id":"{id}","emails":""}}' hx-swap="none" hx-on::after-request="if(event.detail.successful) this.closest('.ss-modal').remove()" style="padding:16px;display:flex;flex-direction:column;gap:12px;">
<div id="share-status" role="status" aria-live="polite" aria-atomic="true"></div>
<label style="color:var(--sheet-fg, #f8fafc);font-size:13px;">{email_label}
<input type="email" name="email" placeholder="{email_ph}" required style="width:100%;padding:8px;background:var(--sheet-bg, #0f172a);border:1px solid var(--sheet-border, #334155);border-radius:4px;color:var(--sheet-fg, #f8fafc);margin-top:4px;" />
</label>
<label style="color:var(--sheet-fg, #f8fafc);font-size:13px;">{permission_label}
<select name="permission" style="width:100%;padding:8px;background:var(--sheet-bg, #0f172a);border:1px solid var(--sheet-border, #334155);border-radius:4px;color:var(--sheet-fg, #f8fafc);margin-top:4px;">
<option value="view">{view}</option>
<option value="comment">{comment}</option>
<option value="edit" selected>{edit}</option>
</select>
</label>
<button type="submit" style="background:#3b82f6;color:white;border:none;padding:10px;border-radius:4px;cursor:pointer;font-weight:600;">{submit}</button>
</form>"##,
        email_label = t(lang, "form.share.email"),
        email_ph = t(lang, "form.share.email_placeholder"),
        permission_label = t(lang, "form.share.permission"),
        view = t(lang, "form.share.view"),
        comment = t(lang, "form.share.comment"),
        edit = t(lang, "form.share.edit"),
        submit = t(lang, "form.share.submit"),
        id = html_escape(&sheet_id)
    ))
}

pub async fn handle_find_replace_form(
    headers: HeaderMap,
    Query(query): Query<HashMap<String, String>>,
    body: Option<Json<serde_json::Value>>,
) -> Html<String> {
    let lang = Lang::from_headers(&headers);
    let mut params = query;
    merge_json_body(&mut params, body);
    let sheet_id = params.get("id").cloned().unwrap_or_else(String::new);
    Html(format!(
        r##"<form class="ss-form" id="find-replace-form" hx-post="/api/sheet/find-replace" hx-vals='{{"id":"{id}","action":"find_replace"}}' hx-target="#find-replace-results" hx-swap="innerHTML" style="padding:16px;display:flex;flex-direction:column;gap:12px;">
<label style="color:var(--sheet-fg, #f8fafc);font-size:13px;">{find}
<input type="text" name="find" placeholder="{find_ph}" required style="width:100%;padding:8px;background:var(--sheet-bg, #0f172a);border:1px solid var(--sheet-border, #334155);border-radius:4px;color:var(--sheet-fg, #f8fafc);margin-top:4px;" />
</label>
<label style="color:var(--sheet-fg, #f8fafc);font-size:13px;">{replace}
<input type="text" name="replace" placeholder="{replace_ph}" style="width:100%;padding:8px;background:var(--sheet-bg, #0f172a);border:1px solid var(--sheet-border, #334155);border-radius:4px;color:var(--sheet-fg, #f8fafc);margin-top:4px;" />
</label>
<div id="find-replace-results"></div>
<button type="submit" style="background:#3b82f6;color:white;border:none;padding:10px;border-radius:4px;cursor:pointer;font-weight:600;">{apply}</button>
</form>"##,
        find = t(lang, "form.find.label"),
        find_ph = t(lang, "form.find.placeholder"),
        replace = t(lang, "form.replace.label"),
        replace_ph = t(lang, "form.replace.placeholder"),
        apply = t(lang, "form.apply"),
        id = html_escape(&sheet_id)
    ))
}

pub async fn handle_conditional_format_form(
    headers: HeaderMap,
    Query(query): Query<HashMap<String, String>>,
    body: Option<Json<serde_json::Value>>,
) -> Html<String> {
    let lang = Lang::from_headers(&headers);
    let mut params = query;
    merge_json_body(&mut params, body);
    let sheet_id = params.get("id").cloned().unwrap_or_else(String::new);
    Html(format!(
        r##"<form class="ss-form" id="cf-form" hx-post="/api/sheet/conditional-format" hx-vals='{{"id":"{id}"}}' hx-swap="none" hx-on::after-request="if(event.detail.successful) this.closest('.ss-modal').remove()" style="padding:16px;display:flex;flex-direction:column;gap:12px;">
<label style="color:var(--sheet-fg, #f8fafc);font-size:13px;">{range_label}
<input type="text" name="range" placeholder="A1:D10" required style="width:100%;padding:8px;background:var(--sheet-bg, #0f172a);border:1px solid var(--sheet-border, #334155);border-radius:4px;color:var(--sheet-fg, #f8fafc);margin-top:4px;" />
</label>
<label style="color:var(--sheet-fg, #f8fafc);font-size:13px;">{rule}
<select name="rule_type" style="width:100%;padding:8px;background:var(--sheet-bg, #0f172a);border:1px solid var(--sheet-border, #334155);border-radius:4px;color:var(--sheet-fg, #f8fafc);margin-top:4px;">
<option value="greater_than">{gt}</option>
<option value="less_than">{lt}</option>
<option value="equal_to">{eq}</option>
<option value="between">{between}</option>
<option value="text_contains">{contains}</option>
<option value="duplicate">{duplicates}</option>
</select>
</label>
<label style="color:var(--sheet-fg, #f8fafc);font-size:13px;">{value}
<input type="text" name="value" placeholder="100" style="width:100%;padding:8px;background:var(--sheet-bg, #0f172a);border:1px solid var(--sheet-border, #334155);border-radius:4px;color:var(--sheet-fg, #f8fafc);margin-top:4px;" />
</label>
<label style="color:var(--sheet-fg, #f8fafc);font-size:13px;">{bg}
<input type="color" name="bg_color" value="#3b82f6" style="width:100%;height:36px;background:var(--sheet-bg, #0f172a);border:1px solid var(--sheet-border, #334155);border-radius:4px;margin-top:4px;" />
</label>
<button type="submit" style="background:#3b82f6;color:white;border:none;padding:10px;border-radius:4px;cursor:pointer;font-weight:600;">{submit}</button>
</form>"##,
        range_label = t(lang, "form.cf.range"),
        rule = t(lang, "form.cf.rule"),
        gt = t(lang, "form.cf.gt"),
        lt = t(lang, "form.cf.lt"),
        eq = t(lang, "form.cf.eq"),
        between = t(lang, "form.cf.between"),
        contains = t(lang, "form.cf.contains"),
        duplicates = t(lang, "form.cf.duplicates"),
        value = t(lang, "form.value"),
        bg = t(lang, "form.cf.bg"),
        submit = t(lang, "form.cf.submit"),
        id = html_escape(&sheet_id)
    ))
}

pub async fn handle_data_validation_form(
    headers: HeaderMap,
    Query(query): Query<HashMap<String, String>>,
    body: Option<Json<serde_json::Value>>,
) -> Html<String> {
    let lang = Lang::from_headers(&headers);
    let mut params = query;
    merge_json_body(&mut params, body);
    let sheet_id = params.get("id").cloned().unwrap_or_else(String::new);
    Html(format!(
        r##"<form class="ss-form" id="dv-form" hx-post="/api/sheet/data-validation" hx-vals='{{"id":"{id}"}}' hx-swap="none" hx-on::after-request="if(event.detail.successful) this.closest('.ss-modal').remove()" style="padding:16px;display:flex;flex-direction:column;gap:12px;">
<label style="color:var(--sheet-fg, #f8fafc);font-size:13px;">{cell}
<input type="text" name="range" placeholder="A1" required style="width:100%;padding:8px;background:var(--sheet-bg, #0f172a);border:1px solid var(--sheet-border, #334155);border-radius:4px;color:var(--sheet-fg, #f8fafc);margin-top:4px;" />
</label>
<label style="color:var(--sheet-fg, #f8fafc);font-size:13px;">{kind}
<select name="kind" style="width:100%;padding:8px;background:var(--sheet-bg, #0f172a);border:1px solid var(--sheet-border, #334155);border-radius:4px;color:var(--sheet-fg, #f8fafc);margin-top:4px;">
<option value="list">{list}</option>
<option value="number">{number}</option>
<option value="date">{date}</option>
<option value="text_length">{text_length}</option>
<option value="custom">{custom}</option>
</select>
</label>
<label style="color:var(--sheet-fg, #f8fafc);font-size:13px;">{values}
<input type="text" name="values" placeholder="{values_ph}" style="width:100%;padding:8px;background:var(--sheet-bg, #0f172a);border:1px solid var(--sheet-border, #334155);border-radius:4px;color:var(--sheet-fg, #f8fafc);margin-top:4px;" />
</label>
<div style="display:grid;grid-template-columns:1fr 1fr;gap:8px;">
<label style="color:var(--sheet-fg, #f8fafc);font-size:13px;"><span data-i18n="sheet-dv-min">Min</span>
<input type="text" name="value1" placeholder="0" style="width:100%;padding:8px;background:var(--sheet-bg, #0f172a);border:1px solid var(--sheet-border, #334155);border-radius:4px;color:var(--sheet-fg, #f8fafc);margin-top:4px;" />
</label>
<label style="color:var(--sheet-fg, #f8fafc);font-size:13px;"><span data-i18n="sheet-dv-max">Max</span>
<input type="text" name="value2" placeholder="10" style="width:100%;padding:8px;background:var(--sheet-bg, #0f172a);border:1px solid var(--sheet-border, #334155);border-radius:4px;color:var(--sheet-fg, #f8fafc);margin-top:4px;" />
</label>
</div>
<label style="color:var(--sheet-fg, #f8fafc);font-size:13px;">{error_msg}
<input type="text" name="error_message" value="{invalid}" style="width:100%;padding:8px;background:var(--sheet-bg, #0f172a);border:1px solid var(--sheet-border, #334155);border-radius:4px;color:var(--sheet-fg, #f8fafc);margin-top:4px;" />
</label>
<button type="submit" style="background:#3b82f6;color:white;border:none;padding:10px;border-radius:4px;cursor:pointer;font-weight:600;">{submit}</button>
</form>"##,
        cell = t(lang, "form.dv.cell"),
        kind = t(lang, "form.dv.kind"),
        list = t(lang, "form.dv.list"),
        number = t(lang, "form.dv.number"),
        date = t(lang, "form.dv.date"),
        text_length = t(lang, "form.dv.text_length"),
        custom = t(lang, "form.dv.custom"),
        values = t(lang, "form.dv.values"),
        values_ph = t(lang, "form.dv.values_placeholder"),
        error_msg = t(lang, "form.dv.error_msg"),
        invalid = t(lang, "toast.invalid_value"),
        submit = t(lang, "form.dv.submit"),
        id = html_escape(&sheet_id)
    ))
}

pub async fn handle_custom_format_form(
    headers: HeaderMap,
    Query(query): Query<HashMap<String, String>>,
    body: Option<Json<serde_json::Value>>,
) -> Html<String> {
    let lang = Lang::from_headers(&headers);
    let mut params = query;
    merge_json_body(&mut params, body);
    let sheet_id = params.get("id").cloned().unwrap_or_else(String::new);
    Html(format!(
        r##"<form class="ss-form" id="cf-custom-form" hx-post="/api/sheet/format" hx-vals='{{"id":"{id}","format_type":"custom"}}' hx-swap="none" hx-on::after-request="if(event.detail.successful) this.closest('.ss-modal').remove()" style="padding:16px;display:flex;flex-direction:column;gap:12px;">
<label style="color:var(--sheet-fg, #f8fafc);font-size:13px;">{range}
<input type="text" name="range" placeholder="A1:A100" required style="width:100%;padding:8px;background:var(--sheet-bg, #0f172a);border:1px solid var(--sheet-border, #334155);border-radius:4px;color:var(--sheet-fg, #f8fafc);margin-top:4px;" />
</label>
<label style="color:var(--sheet-fg, #f8fafc);font-size:13px;">{code}
<input type="text" name="format" placeholder="#,##0.00_);[Red](#,##0.00)" style="width:100%;padding:8px;background:var(--sheet-bg, #0f172a);border:1px solid var(--sheet-border, #334155);border-radius:4px;color:var(--sheet-fg, #f8fafc);margin-top:4px;font-family:monospace;" />
</label>
<div style="color:var(--sheet-muted, #94a3b8);font-size:11px;background:var(--sheet-bg, #0f172a);padding:8px;border-radius:4px;">
<strong>{examples}</strong><br/>
<code>0.00</code> — 1234.56 → 1,234.56<br/>
<code>0.00%</code> — 0.123 → 12.30%<br/>
<code>R$ #,##0.00</code> — 1234.5 → R$ 1,234.50<br/>
<code>dd/mm/yyyy</code> — 45292 → 15/01/2024
</div>
<button type="submit" style="background:#3b82f6;color:white;border:none;padding:10px;border-radius:4px;cursor:pointer;font-weight:600;">{submit}</button>
</form>"##,
        range = t(lang, "form.range"),
        code = t(lang, "form.fmt.code"),
        examples = t(lang, "form.fmt.examples"),
        submit = t(lang, "form.fmt.submit"),
        id = html_escape(&sheet_id)
    ))
}

pub async fn handle_insert_image_form(
    headers: HeaderMap,
    Query(query): Query<HashMap<String, String>>,
    body: Option<Json<serde_json::Value>>,
) -> Html<String> {
    let lang = Lang::from_headers(&headers);
    let mut params = query;
    merge_json_body(&mut params, body);
    let sheet_id = params.get("id").cloned().unwrap_or_else(String::new);
    let file = form_field(
        &t(lang, "form.img.file"),
        r#"<input type="file" name="image" accept="image/*" required style="width:100%;padding:8px;background:var(--sheet-bg, #0f172a);border:1px solid var(--sheet-border, #334155);border-radius:4px;color:var(--sheet-fg, #f8fafc);margin-top:4px;" />"#,
    );
    let anchor = form_field(
        &t(lang, "form.img.anchor"),
        r#"<input type="text" name="anchor" placeholder="B5" value="B5" style="width:100%;padding:8px;background:var(--sheet-bg, #0f172a);border:1px solid var(--sheet-border, #334155);border-radius:4px;color:var(--sheet-fg, #f8fafc);margin-top:4px;" />"#,
    );
    Html(format!(
        r##"<form class="ss-form" id="img-form" hx-post="/api/sheet/format" hx-vals='{{"id":"{id}","format_type":"image"}}' hx-target="#insert-image-modal" hx-swap="outerHTML" enctype="multipart/form-data" style="padding:16px;display:flex;flex-direction:column;gap:12px;">
{file}
{anchor}
<button type="submit" style="background:#3b82f6;color:white;border:none;padding:10px;border-radius:4px;cursor:pointer;font-weight:600;">{submit}</button>
</form>"##,
        submit = t(lang, "form.img.submit"),
        id = html_escape(&sheet_id)
    ))
}

pub async fn handle_print_preview_form(
    headers: HeaderMap,
    Query(query): Query<HashMap<String, String>>,
    body: Option<Json<serde_json::Value>>,
) -> Html<String> {
    let lang = Lang::from_headers(&headers);
    let mut params = query;
    merge_json_body(&mut params, body);
    let sheet_id = params.get("id").cloned().unwrap_or_else(String::new);
    // #3807 — the caption names the orientation the writer will actually use.
    // The writer defaults to portrait, so the form starts there instead of
    // claiming landscape while the PDF renders portrait.
    let portrait_caption = html_escape(&t(lang, "form.print.caption.portrait"));
    let landscape_caption = html_escape(&t(lang, "form.print.caption.landscape"));
    let preview_hint = html_escape(&t(lang, "form.print.preview_hint"));
    let error_note = html_escape(&t(lang, "form.print.error"));
    Html(format!(
        r##"<form class="ss-form" id="print-form" hx-post="/api/sheet/print-preview" hx-vals='{{"format":"pdf"}}' hx-target="#print-preview-result" hx-swap="innerHTML" hx-on::response-error="var s=document.getElementById('print-preview-status');if(s){{s.textContent=this.getAttribute('data-print-error');}}" data-print-error="{error_note}" style="padding:16px;display:flex;flex-direction:column;gap:12px;">
<input type="hidden" name="id" value="{id}" />
<div class="sheet-print-layout" style="display:grid;grid-template-columns:minmax(0,1fr) minmax(13rem,18rem);gap:1rem;align-items:start;">
<div id="print-preview-result" class="print-preview-frame" aria-label="{title}" style="background:var(--sheet-bg, #0f172a);border:1px solid var(--sheet-border, #334155);border-radius:4px;padding:16px;min-height:300px;overflow:auto;">
<p style="color:var(--sheet-muted, #94a3b8);margin:0;">{preview_hint}</p>
</div>
<div style="display:flex;flex-direction:column;gap:12px;">
<label style="color:var(--sheet-fg, #f8fafc);font-size:13px;">{orientation}
<select name="orientation" data-caption-portrait="{portrait_caption}" data-caption-landscape="{landscape_caption}" onchange="var caption=document.getElementById('print-orientation-caption');if(caption){{caption.textContent=this.value==='landscape'?this.getAttribute('data-caption-landscape'):this.getAttribute('data-caption-portrait');}}" style="width:100%;padding:8px;background:var(--sheet-bg, #0f172a);border:1px solid var(--sheet-border, #334155);border-radius:4px;color:var(--sheet-fg, #f8fafc);margin-top:4px;">
<option value="portrait" selected>{portrait}</option>
<option value="landscape">{landscape}</option>
</select>
</label>
<p id="print-orientation-caption" role="status" aria-live="polite" style="color:var(--sheet-muted, #94a3b8);margin:0;font-size:13px;">{portrait_caption}</p>
<label style="color:var(--sheet-fg, #f8fafc);font-size:13px;">{scale}
<input type="number" name="scale" value="100" min="10" max="200" step="1" required style="width:100%;padding:8px;background:var(--sheet-bg, #0f172a);border:1px solid var(--sheet-border, #334155);border-radius:4px;color:var(--sheet-fg, #f8fafc);margin-top:4px;" />
</label>
<button type="submit" style="background:var(--id-accent, #3b82f6);color:var(--id-on-accent, #fff);border:none;padding:10px;border-radius:4px;cursor:pointer;font-weight:600;">{refresh}</button>
<button type="button" data-print-download style="background:var(--id-accent, #3b82f6);color:var(--id-on-accent, #fff);border:none;padding:10px;border-radius:4px;cursor:pointer;font-weight:600;">{download}</button>
<button type="button" data-print-cancel onclick="this.closest('.ss-modal').remove()" style="background:none;border:1px solid var(--sheet-border, #334155);color:var(--sheet-fg, #f8fafc);padding:10px;border-radius:4px;cursor:pointer;font-weight:600;">{cancel}</button>
<p id="print-preview-status" role="status" aria-live="polite" style="color:var(--id-danger, #f87171);margin:0;font-size:13px;"></p>
</div>
</div>
</form>"##,
        title = html_escape(&t(lang, "form.print.title")),
        orientation = t(lang, "form.print.orientation"),
        portrait = t(lang, "form.print.portrait"),
        landscape = t(lang, "form.print.landscape"),
        scale = t(lang, "form.print.scale"),
        refresh = t(lang, "form.print.refresh"),
        download = t(lang, "form.print.download"),
        cancel = t(lang, "form.print.cancel"),
        preview_hint = preview_hint,
        error_note = error_note,
        id = html_escape(&sheet_id)
    ))
}

pub async fn handle_chart_form(
    headers: HeaderMap,
    Query(query): Query<HashMap<String, String>>,
    body: Option<Json<serde_json::Value>>,
) -> Html<String> {
    let lang = Lang::from_headers(&headers);
    let mut params = query;
    merge_json_body(&mut params, body);
    let sheet_id = params.get("id").cloned().unwrap_or_else(String::new);
    let worksheet_index = params
        .get("worksheet_index")
        .cloned()
        .unwrap_or_else(|| "0".to_string());
    let error_text = html_escape(&t(lang, "form.chart.error"));
    let forbidden_text = html_escape(&t(lang, "form.chart.forbidden"));
    let stale_text = html_escape(&t(lang, "form.chart.stale"));
    let invalid_text = html_escape(&t(lang, "form.chart.invalid_range"));
    let empty_text = html_escape(&t(lang, "form.chart.preview_empty"));
    let retry_text = html_escape(&t(lang, "form.chart.retry"));
    let preview_hint = html_escape(&t(lang, "form.chart.preview_hint"));
    let title_placeholder = html_escape(&t(lang, "form.chart.title_placeholder"));
    Html(format!(
        r##"<form class="ss-form gb-chart-form" id="chart-form" hx-post="/api/sheet/chart" hx-vals='{{"id":"{id}"}}' hx-swap="none" data-bound-sheet-id="{id}" data-bound-worksheet="{worksheet_index}" data-chart-error="{error_text}" data-chart-forbidden="{forbidden_text}" data-chart-stale="{stale_text}" data-chart-invalid="{invalid_text}" data-chart-empty="{empty_text}" data-chart-retry="{retry_text}" hx-on::after-request="if(window.gbSheetChartFormAfterRequest)window.gbSheetChartFormAfterRequest(event,this)">
<label class="gb-chart-field"><span>{chart_type}</span>
<select name="chart_type" required>
<option value="bar">{bar}</option>
<option value="line">{line}</option>
<option value="pie">{pie}</option>
<option value="scatter">{scatter}</option>
<option value="area">{area}</option>
<option value="column">{column}</option>
</select>
</label>
<label class="gb-chart-field"><span>{data_range}</span>
<input type="text" name="data_range" placeholder="A1:D10" required autocomplete="off" />
</label>
<label class="gb-chart-field"><span>{label_range}</span>
<input type="text" name="label_range" placeholder="A2:A3" autocomplete="off" />
</label>
<label class="gb-chart-field"><span>{title}</span>
<input type="text" name="title" placeholder="{title_placeholder}" autocomplete="off" />
</label>
<label class="gb-chart-field"><span>{anchor}</span>
<input type="text" name="anchor" value="F2" placeholder="F2" autocomplete="off" />
</label>
<div class="gb-chart-preview" data-chart-preview role="status" aria-live="polite">
<p class="gb-chart-preview-hint" data-chart-preview-hint>{preview_hint}</p>
</div>
<div class="gb-chart-actions">
<button type="submit" class="gb-chart-submit" data-chart-submit>{submit}</button>
<button type="button" class="gb-chart-retry" data-chart-retry hidden>{retry_text}</button>
</div>
<p class="gb-chart-status" data-chart-status role="status" aria-live="polite" aria-atomic="true"></p>
</form>"##,
        chart_type = t(lang, "form.chart.type"),
        bar = t(lang, "form.chart.bar"),
        line = t(lang, "form.chart.line"),
        pie = t(lang, "form.chart.pie"),
        scatter = t(lang, "form.chart.scatter"),
        area = t(lang, "form.chart.area"),
        column = t(lang, "form.chart.column"),
        data_range = t(lang, "form.chart.data_range"),
        label_range = t(lang, "form.chart.label_range"),
        title = t(lang, "form.chart.title"),
        title_placeholder = title_placeholder,
        anchor = t(lang, "form.chart.anchor"),
        submit = t(lang, "form.chart.submit"),
        preview_hint = preview_hint,
        error_text = error_text,
        forbidden_text = forbidden_text,
        stale_text = stale_text,
        invalid_text = invalid_text,
        empty_text = empty_text,
        retry_text = retry_text,
        worksheet_index = html_escape(&worksheet_index),
        id = html_escape(&sheet_id)
    ))
}
