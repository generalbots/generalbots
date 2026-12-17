//! #4442 — server-rendered public vacancy page and application form.

use botcore::i18n::Locale;
use serde_json::json;

use crate::recruitment_public_shell::{
    employment_label, employment_schema_type, escape_html, head, location_display, summary_text,
    tr, work_mode_label,
};
use crate::recruitment_store::VacancyRow;

pub(crate) use crate::recruitment_public_pages::{
    render_closed_page, render_list_page, render_message_page, render_sitemap, sitemap_entries,
};
pub(crate) use crate::recruitment_public_shell::{locale_for, text, FormState};

fn job_posting_json_ld(vacancy: &VacancyRow, canonical: &str, locale: &Locale) -> String {
    let display_location = location_display(locale, vacancy);
    let mut posting = json!({
        "@context": "https://schema.org",
        "@type": "JobPosting",
        "title": &vacancy.position,
        "description": format!("{}\n\n{}", vacancy.description.trim(), vacancy.duties.trim()),
        "employmentType": employment_schema_type(&vacancy.employment_type),
        "hiringOrganization": {
            "@type": "Organization",
            "name": &vacancy.employer,
        },
        "jobLocation": {
            "@type": "Place",
            "address": {
                "@type": "PostalAddress",
                "addressLocality": display_location,
            },
        },
        "url": canonical,
        "directApply": true,
        "identifier": {
            "@type": "PropertyValue",
            "value": vacancy.public_slug.as_deref().unwrap_or_default(),
        },
    });
    if let Some(posted) = vacancy.published_at.as_ref() {
        posting["datePosted"] = json!(posted.to_rfc3339());
    }
    if let Some(deadline) = vacancy.application_deadline.as_ref() {
        posting["validThrough"] = json!(format!("{}T23:59:59Z", deadline.format("%Y-%m-%d")));
    }
    if vacancy.work_mode.eq_ignore_ascii_case("remote") {
        posting["jobLocationType"] = json!("TELECOMMUTE");
        if !vacancy.location.trim().is_empty() {
            posting["applicantLocationRequirements"] = json!({
                "@type": "Country",
                "name": vacancy.location.trim(),
            });
        }
    }
    let serialized = match serde_json::to_string(&posting) {
        Ok(text) => text,
        Err(_) => return String::new(),
    };
    serialized
        .replace('<', "\\u003c")
        .replace('>', "\\u003e")
        .replace('&', "\\u0026")
}

fn error_attr(form: &FormState, name: &str) -> String {
    if form.error(name).is_some() {
        format!(r#" aria-invalid="true" aria-describedby="careers-error-{name}""#)
    } else {
        String::new()
    }
}

fn error_html(form: &FormState, name: &str) -> String {
    match form.error(name) {
        Some(message) => format!(
            r#"<p class="careers-error" id="careers-error-{name}" role="alert">{}</p>"#,
            escape_html(message)
        ),
        None => String::new(),
    }
}

fn input_field(
    locale: &Locale,
    form: &FormState,
    name: &str,
    label_key: &str,
    label_fallback: &str,
    input_type: &str,
    autocomplete: &str,
    maxlength: usize,
    required: bool,
) -> String {
    let label = tr(locale, label_key, label_fallback);
    let value = escape_html(form.value(name));
    let required_attr = if required { " required" } else { "" };
    let aria_required = if required {
        r#" aria-required="true""#
    } else {
        ""
    };
    format!(
        r#"<div class="careers-field">
<label for="careers-{name}">{label}</label>
<input id="careers-{name}" name="{name}" type="{input_type}" value="{value}" maxlength="{maxlength}" autocomplete="{autocomplete}"{required_attr}{aria_required}{invalid}>
{error}
</div>"#,
        invalid = error_attr(form, name),
        error = error_html(form, name),
    )
}

fn application_form(locale: &Locale, vacancy: &VacancyRow, form: &FormState) -> String {
    let organization = vacancy.public_organization.as_deref().unwrap_or("");
    let slug = vacancy.public_slug.as_deref().unwrap_or("");
    let action = format!(
        "/careers/{}/{}",
        escape_html(organization),
        escape_html(slug)
    );
    let name_field = input_field(
        locale,
        form,
        "full_name",
        "hr-careers-label-name",
        "Full name",
        "text",
        "name",
        200,
        true,
    );
    let email_field = input_field(
        locale,
        form,
        "email",
        "hr-careers-label-email",
        "Email",
        "email",
        "email",
        320,
        true,
    );
    let phone_field = input_field(
        locale,
        form,
        "phone",
        "hr-careers-label-phone-optional",
        "Phone (optional)",
        "tel",
        "tel",
        50,
        false,
    );
    let message_label = tr(
        locale,
        "hr-careers-label-message-optional",
        "Cover letter (optional)",
    );
    let message_value = escape_html(form.value("cover_letter"));
    let message_error = error_html(form, "cover_letter");
    let request_key = escape_html(&form.request_key);
    let alert_summary = if form.errors.is_empty() {
        String::new()
    } else {
        format!(
            r#"<p class="careers-alert" role="alert">{}</p>"#,
            escape_html(&tr(
                locale,
                "hr-careers-form-errors",
                "Please correct the highlighted fields."
            ))
        )
    };
    let submit = tr(locale, "hr-careers-submit", "Submit application");
    format!(
        r#"<section class="careers-card" aria-labelledby="careers-apply-title">
<h2 id="careers-apply-title">{apply_title}</h2>
<p class="careers-privacy">{contact_hint}</p>
<p class="careers-privacy">{privacy}</p>
{alert_summary}
<form class="careers-form" method="post" action="{action}/apply" novalidate>
<input type="hidden" name="request_key" value="{request_key}">
<div class="careers-hp" aria-hidden="true">
<input id="careers-website" name="website" type="text" tabindex="-1" autocomplete="off" aria-hidden="true">
</div>
{name_field}
{email_field}
{phone_field}
<div class="careers-field">
<label for="careers-cover_letter">{message_label}</label>
<textarea id="careers-cover_letter" name="cover_letter" maxlength="4000" rows="5"{message_invalid}>{message_value}</textarea>
{message_error}
</div>
<div class="careers-actions">
<button type="submit" class="careers-btn">{submit}</button>
</div>
</form>
</section>"#,
        apply_title = tr(locale, "hr-careers-apply-title", "Apply for this role"),
        contact_hint = tr(
            locale,
            "hr-careers-contact-hint",
            "We use your contact details only to review and respond to this application."
        ),
        privacy = tr(
            locale,
            "hr-careers-privacy",
            "Your name, email, phone and message are stored for this vacancy only and are visible only to authorized HR reviewers."
        ),
        message_invalid = error_attr(form, "cover_letter"),
    )
}

pub(crate) fn render_vacancy_page(
    vacancy: &VacancyRow,
    locale: &Locale,
    canonical: &str,
    applied: bool,
    form: &FormState,
) -> String {
    let title = format!("{} — {}", vacancy.position, vacancy.employer);
    let description = summary_text(
        &format!("{} {}", vacancy.description, vacancy.employer),
        160,
    );
    let organization = vacancy.public_organization.as_deref().unwrap_or("");
    let back_href = format!("/careers/{}", escape_html(organization));
    let display_location = location_display(locale, vacancy);
    let posted = vacancy
        .published_at
        .as_ref()
        .map(|date| date.format("%Y-%m-%d").to_string())
        .unwrap_or_default();
    let deadline = vacancy
        .application_deadline
        .as_ref()
        .map(|date| date.to_string())
        .unwrap_or_default();
    let deadline_item = if deadline.is_empty() {
        String::new()
    } else {
        format!(
            "<div><dt>{}</dt><dd>{}</dd></div>",
            escape_html(&tr(locale, "hr-careers-deadline", "Apply by")),
            escape_html(&deadline)
        )
    };
    let json_ld = job_posting_json_ld(vacancy, canonical, locale);
    let json_ld_tag = if json_ld.is_empty() {
        String::new()
    } else {
        format!(r#"<script type="application/ld+json">{json_ld}</script>"#)
    };
    let noindex = applied || !form.errors.is_empty();
    let confirmation = if applied {
        format!(
            r#"<p class="careers-success" role="status">{}</p>
<p>{}</p>"#,
            escape_html(&tr(
                locale,
                "hr-careers-confirmation",
                "Thank you — your application was received."
            )),
            escape_html(&tr(
                locale,
                "hr-careers-confirmation-note",
                "You can close this page. We will contact you using the details you provided."
            ))
        )
    } else {
        String::new()
    };
    let application = if applied {
        String::new()
    } else {
        application_form(locale, vacancy, form)
    };
    format!(
        r#"{}<body>
<main class="careers-page">
<header class="careers-header">
<h1>{}</h1>
<p class="careers-employer">{}</p>
</header>
{confirmation}
<dl class="careers-meta">
<div><dt>{}</dt><dd>{}</dd></div>
<div><dt>{}</dt><dd>{}</dd></div>
<div><dt>{}</dt><dd>{}</dd></div>
<div><dt>{}</dt><dd>{}</dd></div>
<div><dt>{}</dt><dd>{}</dd></div>
<div><dt>{}</dt><dd>{}</dd></div>
{deadline_item}
</dl>
<section class="careers-section" aria-labelledby="careers-about">
<h2 id="careers-about">{}</h2>
<p class="careers-text">{}</p>
</section>
<section class="careers-section" aria-labelledby="careers-duties">
<h2 id="careers-duties">{}</h2>
<p class="careers-text">{}</p>
</section>
{application}
<p class="careers-back"><a href="{back_href}">{}</a></p>
</main>
{json_ld_tag}
</body>
</html>"#,
        head(locale, &title, &description, Some(canonical), noindex),
        escape_html(&vacancy.position),
        escape_html(&vacancy.employer),
        escape_html(&tr(locale, "hr-careers-employer", "Employer")),
        escape_html(&vacancy.employer),
        escape_html(&tr(locale, "hr-careers-department", "Department")),
        escape_html(&vacancy.department),
        escape_html(&tr(locale, "hr-careers-location", "Location")),
        escape_html(&display_location),
        escape_html(&tr(locale, "hr-careers-work-mode", "Work arrangement")),
        escape_html(&work_mode_label(locale, &vacancy.work_mode)),
        escape_html(&tr(locale, "hr-careers-employment-type", "Employment type")),
        escape_html(&employment_label(locale, &vacancy.employment_type)),
        escape_html(&tr(locale, "hr-careers-posted", "Posted")),
        escape_html(&posted),
        escape_html(&tr(locale, "hr-careers-about", "About the role")),
        escape_html(&vacancy.description),
        escape_html(&tr(locale, "hr-careers-duties", "Duties")),
        escape_html(&vacancy.duties),
        escape_html(&tr(locale, "hr-careers-back", "All open positions")),
    )
}
