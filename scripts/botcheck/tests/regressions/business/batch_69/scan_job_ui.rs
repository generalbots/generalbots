use super::scan_job_model::{progress, summary_status, NormalizedJob};

pub struct RenderState<'a> {
    pub job: Option<&'a NormalizedJob>,
    pub status: &'a str,
    pub active_job_id: &'a str,
}

fn status_label(status: &str) -> &'static str {
    match status {
        "queued" => "Queued",
        "running" => "Scanning pages",
        "completed" => "Scan completed",
        "completed_with_failures" => "Completed with failed pages",
        "failed" => "Scan failed",
        "expired" => "No longer available",
        "read_failed" => "Status unavailable",
        "waiting" => "Waiting for the job",
        "submitting" => "Submitting…",
        "submit_failed" => "Submission failed",
        "submit_unknown" => "Submission not confirmed",
        "invalid_id" => "Invalid job ID",
        _ => "Not recorded",
    }
}

fn page_label(status: &str) -> &'static str {
    match status {
        "completed" => "Text layer",
        "ocr_completed" => "OCR",
        "failed" => "Failed",
        _ => "Not recorded",
    }
}

fn output_label(name: &str) -> &'static str {
    match name {
        "text" => "Text",
        "markdown" => "Markdown",
        "json" => "JSON",
        _ => "Output",
    }
}

fn escape_text(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn status_of(state: &RenderState) -> String {
    match state.job {
        Some(job) => summary_status(job),
        None => match state.status {
            "idle" | "queued" | "running" | "completed" | "completed_with_failures"
            | "failed" | "expired" | "read_failed" | "waiting" | "submitting"
            | "submit_failed" | "submit_unknown" | "invalid_id" => state.status.to_string(),
            _ => "unknown".to_string(),
        },
    }
}

fn render_pages(job: &NormalizedJob) -> String {
    let (reported, total) = progress(job);
    let mut html = format!(
        "<div class=\"scan-progress\"><span>{reported} of {total} pages</span>"
    );
    if job.failed_pages > 0 {
        let joined = job
            .failed_page_numbers
            .iter()
            .map(|page| page.to_string())
            .collect::<Vec<String>>()
            .join(", ");
        html.push_str(&format!(
            " <span class=\"scan-failed-count\">Failed pages: {joined}</span>"
        ));
    }
    html.push_str("</div>");
    if job.pages.is_empty() {
        return html;
    }
    html.push_str("<ul class=\"scan-page-list\">");
    for page in &job.pages {
        html.push_str(&format!(
            "<li class=\"scan-page\" data-page=\"{}\"><span class=\"scan-page-number\">Page {}</span><span class=\"status-pill\">{}</span>",
            page.page,
            page.page,
            page_label(&page.status)
        ));
        if !page.error.is_empty() {
            html.push_str(&format!(
                "<span class=\"scan-page-error\">{}</span>",
                escape_text(&page.error)
            ));
        }
        html.push_str("</li>");
    }
    html.push_str("</ul>");
    html
}

fn render_outputs(job: &NormalizedJob) -> String {
    if job.available_outputs.is_empty() {
        return "<p class=\"scan-outputs-empty\">No text, Markdown or JSON was returned for this job yet.</p>".to_string();
    }
    let mut html = String::from("<div class=\"scan-outputs\"><div class=\"scan-output-tabs\" role=\"tablist\">");
    for (index, name) in job.available_outputs.iter().enumerate() {
        html.push_str(&format!(
            "<button type=\"button\" role=\"tab\" class=\"tab scan-output-tab{}\" data-output=\"{}\" aria-selected=\"{}\">{}</button>",
            if index == 0 { " active" } else { "" },
            name,
            if index == 0 { "true" } else { "false" },
            output_label(name)
        ));
    }
    html.push_str("</div>");
    for (index, name) in job.available_outputs.iter().enumerate() {
        let value = match name.as_str() {
            "text" => &job.outputs.text,
            "markdown" => &job.outputs.markdown,
            _ => &job.outputs.json,
        };
        html.push_str(&format!(
            "<pre class=\"scan-output\" data-output=\"{}\" role=\"tabpanel\"{}>{}</pre>",
            name,
            if index == 0 { "" } else { " hidden" },
            escape_text(value)
        ));
    }
    html.push_str("<div class=\"scan-output-actions\"><button type=\"button\" class=\"btn btn-sm\" id=\"visionScanCopy\">Copy</button></div></div>");
    html
}

pub fn render_job(state: &RenderState) -> String {
    let status = status_of(state);
    let mut html = String::new();
    if let Some(job) = state.job {
        let file_name = if job.file_name.is_empty() {
            "Document".to_string()
        } else {
            job.file_name.clone()
        };
        html.push_str(&format!(
            "<div class=\"scan-head\"><strong class=\"scan-file\">{}</strong><span class=\"status-pill\">{}</span></div>",
            escape_text(&file_name),
            status_label(&status)
        ));
        html.push_str(&format!(
            "<p class=\"scan-job-id\"><code>Job {}</code></p>",
            escape_text(&job.id)
        ));
        html.push_str(&render_pages(job));
        if job.partial {
            html.push_str("<p class=\"scan-warning\" role=\"status\" aria-live=\"polite\">Some pages failed. The outputs below cover only the pages that succeeded; this document is not complete.</p>");
        }
        if !job.error.is_empty() {
            html.push_str(&format!(
                "<p class=\"scan-error\" role=\"status\" aria-live=\"polite\">{}</p>",
                escape_text(&job.error)
            ));
        }
        if job.status == "completed" {
            html.push_str(&render_outputs(job));
        }
        return html;
    }
    match state.status {
        "expired" => {
            let message = if state.active_job_id.is_empty() {
                "No longer available".to_string()
            } else {
                format!(
                    "Job {} is no longer available.",
                    escape_text(state.active_job_id)
                )
            };
            html.push_str(&format!(
                "<p class=\"scan-error\" role=\"status\" aria-live=\"polite\">{message}</p>"
            ));
            html.push_str("<p class=\"scan-hint\">The server keeps a bounded number of document jobs in memory and drops them on restart or when the queue fills. Nothing was reprocessed automatically; choose New scan to upload the document again.</p>");
        }
        "read_failed" => {
            html.push_str("<p class=\"scan-error\" role=\"status\" aria-live=\"polite\">The job status could not be read. No new submission was made.</p>");
        }
        "waiting" => {
            html.push_str("<p class=\"scan-hint\">The submission is still being confirmed. This page keeps checking the job list without uploading the file again.</p>");
        }
        "submit_unknown" => {
            html.push_str("<p class=\"scan-error\" role=\"status\" aria-live=\"polite\">The network dropped before the server confirmed the job. It may still be running; Retry status checks the recent jobs without uploading again.</p>");
        }
        "submit_failed" | "invalid_id" => {
            html.push_str(&format!(
                "<p class=\"scan-error\" role=\"status\" aria-live=\"polite\">{}</p>",
                status_label(state.status)
            ));
        }
        _ => {}
    }
    html
}
