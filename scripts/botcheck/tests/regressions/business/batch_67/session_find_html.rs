//! HTML renderers for the #3971 VDI session rail/find model.

use super::session_find_model::{Connection, Selection, Session};

pub fn esc_html(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

pub fn esc_attr(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn is_selected(selected: Option<&Selection>, kind: &str, id: &str) -> bool {
    selected
        .map(|selection| selection.kind == kind && selection.id == id)
        == Some(true)
}

pub fn select_button(
    kind: &str,
    id: &str,
    expanded: bool,
    name: &str,
    selected: Option<&Selection>,
    find_active: bool,
) -> String {
    let pressed = is_selected(selected, kind, id);
    let label = if kind == "session" {
        "Select this session"
    } else {
        "Select this saved connection"
    };
    format!(
        r#"<button type="button" class="vdi-session-select" data-select-{kind}="{}" aria-pressed="{}" aria-expanded="{}" aria-controls="{}" aria-label="{}">"#,
        esc_attr(id),
        if pressed { "true" } else { "false" },
        if pressed && expanded { "true" } else { "false" },
        if find_active {
            "vdi-find-detail"
        } else {
            "vdi-session-detail"
        },
        esc_attr(&format!("{label}: {name}")),
    )
}

fn machine_name(session: &Session) -> String {
    if !session.name.is_empty() {
        return session.name.clone();
    }
    if !session.host.is_empty() {
        return format!("{}:{}", session.host, session.port);
    }
    "Desktop".to_string()
}

pub fn session_row_html(
    session: &Session,
    personal: &str,
    selected: Option<&Selection>,
    detail_open: bool,
    find_active: bool,
) -> String {
    let state = if session.state.is_empty() {
        "connecting"
    } else {
        session.state.as_str()
    };
    let host = if session.host.is_empty() {
        String::new()
    } else {
        format!("{}:{}", session.host, session.port)
    };
    let meta = [host, session.protocol.to_uppercase(), state.to_string()]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" · ");
    let title = if personal.is_empty() {
        machine_name(session)
    } else {
        personal.to_string()
    };
    let machine = if personal.is_empty() {
        String::new()
    } else {
        format!(
            r#"<span class="vdi-session-machine">{}</span>"#,
            esc_html(&machine_name(session))
        )
    };
    format!(
        r#"<div class="vdi-session-row{}" role="listitem" data-session-id="{}"><span class="vdi-session-icon" aria-hidden="true">&#128421;</span>{}<span class="vdi-session-body"><span class="vdi-session-name">{}</span>{}<span class="vdi-session-meta">{}</span></span></button><span class="vdi-session-state" data-state="{}">{}</span></div>"#,
        if is_selected(selected, "session", &session.id) {
            " is-selected"
        } else {
            ""
        },
        esc_attr(&session.id),
        select_button(
            "session",
            &session.id,
            detail_open,
            &title,
            selected,
            find_active
        ),
        esc_html(&title),
        machine,
        esc_html(&meta),
        esc_html(state),
        esc_html(state),
    )
}

pub fn connection_row_html(
    connection: &Connection,
    personal: &str,
    selected: Option<&Selection>,
    detail_open: bool,
    find_active: bool,
) -> String {
    let label = if !personal.is_empty() {
        personal.to_string()
    } else if !connection.name.is_empty() {
        connection.name.clone()
    } else {
        "Desktop".to_string()
    };
    let meta = format!(
        "{}:{} · {}",
        connection.host,
        connection.port,
        connection.protocol.to_uppercase()
    );
    let last_used = match &connection.last_used_at {
        Some(value) if !value.is_empty() => format!(
            r#"<span class="vdi-session-meta">Last used: {}</span>"#,
            esc_html(value)
        ),
        _ => String::new(),
    };
    format!(
        r#"<div class="vdi-session-row{}" role="listitem" data-connection-id="{}"><span class="vdi-session-icon" aria-hidden="true">&#128187;</span>{}<span class="vdi-session-body"><span class="vdi-session-name">{}</span><span class="vdi-session-meta">{}</span>{}</span></button></div>"#,
        if is_selected(selected, "connection", &connection.id) {
            " is-selected"
        } else {
            ""
        },
        esc_attr(&connection.id),
        select_button(
            "connection",
            &connection.id,
            detail_open,
            &label,
            selected,
            find_active
        ),
        esc_html(&label),
        esc_html(&meta),
        last_used,
    )
}

pub fn detail_html(
    selection: &Selection,
    session: Option<&Session>,
    connection: Option<&Connection>,
    personal_label: &str,
) -> String {
    let (title, machine, meta, used, actions, label) =
        if let Some(session) = session {
            let title = if personal_label.is_empty() {
                machine_name(session)
            } else {
                personal_label.to_string()
            };
            let machine = machine_name(session);
            let meta = format!(
                "{}:{} · {} · {}",
                session.host,
                session.port,
                session.protocol.to_uppercase(),
                if session.state.is_empty() {
                    "connecting"
                } else {
                    session.state.as_str()
                }
            );
            let action = if session.state != "ready" {
                format!(
                    r#"<button type="button" class="btn btn-primary btn-xs" data-session-resume="{}">Resume</button>"#,
                    esc_attr(&session.id)
                )
            } else {
                format!(
                    r#"<button type="button" class="btn btn-secondary btn-xs" data-session-focus="{}">Show</button>"#,
                    esc_attr(&session.id)
                )
            };
            let actions = format!(
                r#"{}{}{}"#,
                action,
                format!(
                    r#"<button type="button" class="btn btn-ghost btn-xs" data-session-help="{}">Help</button>"#,
                    esc_attr(&session.id)
                ),
                format!(
                    r#"<button type="button" class="btn btn-danger btn-xs" data-session-end="{}">End</button>"#,
                    esc_attr(&session.id)
                ),
            );
            (title, machine, meta, String::new(), actions, personal_label.to_string())
        } else if let Some(connection) = connection {
            let title = if !personal_label.is_empty() {
                personal_label.to_string()
            } else if !connection.name.is_empty() {
                connection.name.clone()
            } else {
                "Desktop".to_string()
            };
            let machine = if !connection.name.is_empty() {
                connection.name.clone()
            } else {
                "Desktop".to_string()
            };
            let meta = format!(
                "{}:{} · {}",
                connection.host,
                connection.port,
                connection.protocol.to_uppercase()
            );
            let used = match &connection.last_used_at {
                Some(value) if !value.is_empty() => format!("Last used: {value}"),
                _ => String::new(),
            };
            let actions = format!(
                r#"<button type="button" class="btn btn-primary btn-xs" data-connect-connection="{}">Connect</button>"#,
                esc_attr(&connection.id)
            );
            (
                title,
                machine,
                meta,
                used,
                actions,
                personal_label.to_string(),
            )
        } else {
            return String::new();
        };
    let used_html = if used.is_empty() {
        String::new()
    } else {
        format!(r#"<p class="vdi-detail-meta">{}</p>"#, esc_html(&used))
    };
    format!(
        r#"<div class="vdi-session-detail-head"><h3 id="vdi-detail-title">Selected desktop</h3><button type="button" class="btn btn-ghost btn-xs" data-detail-close="true" aria-label="Close details">&#10005;</button></div><p class="vdi-detail-name">{}</p><p class="vdi-detail-meta"><span class="vdi-detail-field">Machine name</span> {}</p><p class="vdi-detail-meta">{}</p>{}<div class="vdi-detail-label"><label for="vdi-display-label">Your label</label><input id="vdi-display-label" class="input" type="text" maxlength="60" value="{}"><button type="button" class="btn btn-secondary btn-xs" data-label-save="{}:{}">Save label</button></div><p class="vdi-detail-hint">Shown only to you. The machine name and host stay unchanged.</p><div class="vdi-session-actions">{}</div>"#,
        esc_html(&title),
        esc_html(&machine),
        esc_html(&meta),
        used_html,
        esc_attr(&label),
        esc_attr(&selection.kind),
        esc_attr(&selection.id),
        actions,
    )
}
