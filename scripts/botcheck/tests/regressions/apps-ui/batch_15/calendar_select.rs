use super::*;

// ── #3156 calendar select (03_calendar_select.js) ──────────────────────────

#[derive(Clone, Debug)]
pub(crate) struct SelectOption {
    pub(crate) value: String,
    pub(crate) text_content: String,
    pub(crate) selected: bool,
    pub(crate) default_selected: bool,
    pub(crate) style_color: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct FakeSelect {
    pub(crate) options: Vec<SelectOption>,
    pub(crate) value: String,
    pub(crate) text_content: String,
}

pub(crate) fn is_hex_color_ci(value: &str) -> bool {
    match Regex::new(r"(?i)^#[0-9a-f]{6}$") {
        Ok(regex) => regex.is_match(value),
        Err(error) => {
            assert!(false, "regex: {error}");
            false
        }
    }
}

pub(crate) fn calendar_id(cal: &Value) -> String {
    cal.get("id")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string()
}

pub(crate) fn calendar_name(cal: &Value) -> String {
    cal.get("name")
        .and_then(Value::as_str)
        .filter(|name| !name.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| calendar_id(cal))
}

pub(crate) fn calendar_is_primary(cal: &Value) -> bool {
    cal.get("is_primary").and_then(Value::as_bool) == Some(true)
}

pub(crate) fn populate_calendar_select(select: &mut FakeSelect, data: &Value) -> String {
    let chosen = select.value.clone();
    let list: Vec<&Value> = match data {
        Value::Array(items) => items.iter().collect(),
        Value::Object(map) => map
            .get("calendars")
            .and_then(Value::as_array)
            .map(|items| items.iter().collect())
            .unwrap_or_default(),
        _ => Vec::new(),
    };
    let list: Vec<&Value> = list
        .into_iter()
        .filter(|cal| cal.get("id").and_then(Value::as_str).is_some_and(|id| !id.is_empty()))
        .collect();

    select.text_content.clear();
    select.options.clear();

    if list.is_empty() {
        select.options.push(SelectOption {
            value: String::new(),
            text_content: "Default Calendar".to_string(),
            selected: false,
            default_selected: false,
            style_color: None,
        });
        select.value.clear();
        return String::new();
    }

    let primary = list
        .iter()
        .copied()
        .find(|cal| calendar_is_primary(cal))
        .or_else(|| list.first().copied());
    let primary_id = primary.map(calendar_id).unwrap_or_default();

    for cal in &list {
        let id = calendar_id(cal);
        let name = calendar_name(cal);
        let primary_cal = calendar_is_primary(cal);
        let mut option = SelectOption {
            value: id.clone(),
            text_content: if primary_cal {
                name
            } else {
                format!("● {name}")
            },
            selected: false,
            default_selected: false,
            style_color: None,
        };
        if !primary_cal {
            if let Some(color) = cal.get("color").and_then(Value::as_str) {
                if is_hex_color_ci(color) {
                    option.style_color = Some(color.to_string());
                }
            }
        }
        if id == primary_id {
            option.selected = true;
            option.default_selected = true;
        }
        select.options.push(option);
    }

    let keep = !chosen.is_empty() && list.iter().any(|cal| calendar_id(cal) == chosen);
    select.value = if keep {
        chosen
    } else {
        primary_id
    };
    select.value.clone()
}

// ── #3212 RSVP state (05b_rsvp.js) ──────────────────────────────────────────

pub(crate) fn rsvp_t(key: &str, fallback: &str) -> String {
    const STRINGS: &[(&str, &str)] = &[
        ("calendar-rsvp-accepted", "Accepted"),
        ("calendar-rsvp-declined", "Declined"),
        ("calendar-rsvp-tentative", "Maybe"),
        ("calendar-rsvp-pending", "Pending"),
        ("calendar-attendees-heading", "Guests"),
        ("action-accept", "Accept"),
        ("action-decline", "Decline"),
    ];
    STRINGS
        .iter()
        .find(|(candidate, _)| *candidate == key)
        .map(|(_, value)| (*value).to_string())
        .unwrap_or_else(|| fallback.to_string())
}

pub(crate) fn normalize_status(raw: &str) -> &'static str {
    match raw.trim().to_lowercase().as_str() {
        "accepted" | "yes" => "accepted",
        "declined" | "no" => "declined",
        "tentative" | "maybe" => "tentative",
        _ => "pending",
    }
}

pub(crate) fn status_label(status: &str) -> String {
    let normalized = normalize_status(status);
    match normalized {
        "accepted" => rsvp_t("calendar-rsvp-accepted", "Accepted"),
        "declined" => rsvp_t("calendar-rsvp-declined", "Declined"),
        "tentative" => rsvp_t("calendar-rsvp-tentative", "Maybe"),
        _ => rsvp_t("calendar-rsvp-pending", "Pending"),
    }
}

pub(crate) fn escape_html(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

#[derive(Clone, Debug)]
pub(crate) struct StoredAttendee {
    pub(crate) email: String,
    pub(crate) name: String,
    pub(crate) status: String,
}

#[derive(Clone, Debug)]
pub(crate) struct RsvpRow {
    pub(crate) email: String,
    pub(crate) name: String,
    pub(crate) status: String,
    pub(crate) is_self: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct RsvpRender {
    pub(crate) count: usize,
    pub(crate) is_guest: bool,
    pub(crate) self_status: String,
    pub(crate) html: String,
}

pub(crate) fn rsvp_rows(
    attendees: &[String],
    stored: &[StoredAttendee],
    me: &str,
) -> Vec<RsvpRow> {
    let mine = me.trim().to_lowercase();
    let mut by_email: Vec<(String, StoredAttendee)> = Vec::new();
    for row in stored {
        let email = row.email.trim().to_lowercase();
        if email.is_empty() {
            continue;
        }
        if let Some(position) = by_email.iter().position(|(key, _)| *key == email) {
            by_email[position].1 = row.clone();
        } else {
            by_email.push((email, row.clone()));
        }
    }
    let mut order: Vec<String> = Vec::new();
    for raw in attendees {
        let email = raw.trim().to_lowercase();
        if !email.is_empty() && !order.contains(&email) {
            order.push(email);
        }
    }
    for (email, _) in &by_email {
        if !order.contains(email) {
            order.push(email.clone());
        }
    }
    order
        .into_iter()
        .map(|email| {
            let stored_row = by_email
                .iter()
                .find(|(key, _)| *key == email)
                .map(|(_, row)| row.clone());
            let name = stored_row
                .as_ref()
                .map(|row| row.name.clone())
                .unwrap_or_default();
            let status = normalize_status(
                stored_row
                    .as_ref()
                    .map(|row| row.status.as_str())
                    .unwrap_or(""),
            )
            .to_string();
            let is_self = !mine.is_empty() && email == mine;
            RsvpRow {
                email,
                name,
                status,
                is_self,
            }
        })
        .collect()
}

pub(crate) fn rsvp_render(
    attendees: &[String],
    stored: &[StoredAttendee],
    me: &str,
) -> RsvpRender {
    let list = rsvp_rows(attendees, stored, me);
    let self_row = list.iter().find(|row| row.is_self).cloned();
    let html = list
        .iter()
        .map(|row| {
            let class_name = if row.is_self {
                "rsvp-row rsvp-row-self"
            } else {
                "rsvp-row"
            };
            let display_name = if row.name.is_empty() {
                row.email.as_str()
            } else {
                row.name.as_str()
            };
            format!(
                r#"<div class="{}"><span class="rsvp-name" title="{}">{}</span><span class="rsvp-pill rsvp-pill-{}">{}</span></div>"#,
                class_name,
                escape_html(&row.email),
                escape_html(display_name),
                row.status,
                escape_html(&status_label(&row.status))
            )
        })
        .collect::<Vec<_>>()
        .join("");
    RsvpRender {
        count: list.len(),
        is_guest: self_row.is_some(),
        self_status: self_row
            .as_ref()
            .map(|row| row.status.clone())
            .unwrap_or_default(),
        html,
    }
}

pub(crate) fn rsvp_actions_html(active_status: &str) -> String {
    let active = normalize_status(active_status);
    let pressed = |status: &str| -> &'static str {
        if status == active {
            r#" aria-pressed="true""#
        } else {
            ""
        }
    };
    format!(
        r#"<button type="button" class="rsvp-action btn-primary" data-rsvp-status="accepted"{} data-i18n="action-accept">{}</button> <button type="button" class="rsvp-action btn-secondary" data-rsvp-status="tentative"{} data-i18n="calendar-rsvp-tentative">{}</button> <button type="button" class="rsvp-action btn-secondary" data-rsvp-status="declined"{} data-i18n="action-decline">{}</button>"#,
        pressed("accepted"),
        escape_html(&rsvp_t("action-accept", "Accept")),
        pressed("tentative"),
        escape_html(&rsvp_t("calendar-rsvp-tentative", "Maybe")),
        pressed("declined"),
        escape_html(&rsvp_t("action-decline", "Decline")),
    )
}

pub(crate) fn rsvp_calendar_heading(count: usize) -> String {
    format!("{} ({})", rsvp_t("calendar-attendees-heading", "Guests"), count)
}

pub(crate) fn rsvp_calendar_name(calendars: &HashMap<String, String>, id: &str) -> String {
    if id.is_empty() {
        return String::new();
    }
    calendars
        .get(&id.to_lowercase())
        .cloned()
        .unwrap_or_default()
}

// ── #3463 notification confirmation (calendar-direct.js + invite-prompt) ───

pub(crate) struct NotifyEnv {
    pub(crate) storage: HashMap<String, String>,
    pub(crate) modal_present: bool,
}

pub(crate) fn confirm_notify(kind: &str, guests: Option<i64>, env: &mut NotifyEnv) -> String {
    let _ = kind;
    if guests.map(|count| count <= 0).unwrap_or(true) {
        return "never".to_string();
    }
    if let Some(remembered) = env.storage.get("calendar:notify-preference") {
        if remembered == "always" || remembered == "never" {
            return remembered.clone();
        }
    }
    if !env.modal_present {
        return "never".to_string();
    }
    "prompt".to_string()
}
