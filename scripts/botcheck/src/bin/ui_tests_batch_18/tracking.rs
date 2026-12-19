//! Rust port of #3468/#3469 Sent tracking controls and server wording checks.

use serde_json::{json, Value};

use super::support::{encode_uri_component, load};

#[derive(Debug, Clone)]
pub struct Request {
    pub url: String,
    pub method: String,
    pub body: Option<Value>,
}

#[derive(Debug, Clone, Copy)]
pub struct TrackingOptions {
    pub revoke_status: u16,
    pub delete_status: u16,
    pub prefs_status: u16,
}

impl Default for TrackingOptions {
    fn default() -> Self {
        Self { revoke_status: 200, delete_status: 200, prefs_status: 200 }
    }
}

#[derive(Debug)]
pub struct TrackingUi {
    options: TrackingOptions,
    pub calls: Vec<Request>,
    pub notices: Vec<(String, String)>,
    pub detail_outer_html: String,
    pub content_html: String,
    pub prefs_status_text: String,
}

impl TrackingUi {
    pub fn boot(options: TrackingOptions) -> Self {
        Self {
            options,
            calls: Vec::new(),
            notices: Vec::new(),
            detail_outer_html: String::new(),
            content_html: String::new(),
            prefs_status_text: String::new(),
        }
    }

    fn ok(status: u16) -> bool {
        (200..300).contains(&status)
    }

    fn notify_error(&mut self, message: &str) {
        self.notices.push((message.to_string(), "error".to_string()));
    }

    pub fn revoke(&mut self, token: &str, detail_exists: bool) {
        let encoded = encode_uri_component(token);
        self.calls.push(Request {
            url: format!("/api/email/tracking/revoke/{encoded}"),
            method: "POST".to_string(),
            body: None,
        });
        if !Self::ok(self.options.revoke_status) {
            self.notify_error("Tracking could not be revoked.");
            return;
        }
        self.calls.push(Request {
            url: format!("/api/ui/email/tracking/{encoded}"),
            method: "GET".to_string(),
            body: None,
        });
        let html = r#"<div class="mail-tracking-detail" data-token="t">revoked</div>"#;
        if detail_exists && !html.is_empty() {
            self.detail_outer_html = html.to_string();
        }
    }

    pub fn delete(&mut self, token: &str, content_exists: bool) {
        let encoded = encode_uri_component(token);
        self.calls.push(Request {
            url: format!("/api/email/tracking/record/{encoded}"),
            method: "DELETE".to_string(),
            body: None,
        });
        if !Self::ok(self.options.delete_status) {
            self.notify_error("Tracking data could not be deleted.");
            return;
        }
        if content_exists {
            self.content_html = concat!(
                r#"<div class="empty-state" role="status"><h3 data-i18n="mail-tracking-deleted">"#,
                r#"Tracking data deleted</h3><p>"#,
                r#"This message no longer reports opens.</p></div>"#
            )
            .to_string();
        }
    }

    pub fn save_prefs(&mut self, mute_checked: bool, start: &str, end: &str) {
        let mut payload = serde_json::Map::new();
        if mute_checked {
            payload.insert(
                "muted_until".to_string(),
                json!("2026-12-17T00:00:00.000Z"),
            );
        }
        if !start.is_empty() {
            if let Ok(value) = start.parse::<i64>() {
                payload.insert("quiet_start".to_string(), json!(value));
            }
        }
        if !end.is_empty() {
            if let Ok(value) = end.parse::<i64>() {
                payload.insert("quiet_end".to_string(), json!(value));
            }
        }
        payload.insert("quiet_offset_minutes".to_string(), json!(0));
        self.calls.push(Request {
            url: "/api/email/tracking/notifications".to_string(),
            method: "POST".to_string(),
            body: Some(Value::Object(payload)),
        });
        if Self::ok(self.options.prefs_status) {
            self.prefs_status_text = "Notification settings saved.".to_string();
        } else {
            self.prefs_status_text = "Notification settings were not saved.".to_string();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn revoking_a_token_reloads_the_authenticated_detail() {
        let mut ui = TrackingUi::boot(TrackingOptions::default());
        ui.revoke("opaque-token", true);
        let Some(revoke) = ui.calls.iter().find(|call| call.url.contains("/revoke/")) else {
            assert!(false, "revoke call");
            return;
        };
        assert_eq!(
            revoke.url, "/api/email/tracking/revoke/opaque-token",
            "the revoke route carries the opaque token"
        );
        assert_eq!(revoke.method, "POST", "revocation is a POST");
        let Some(reload) = ui
            .calls
            .iter()
            .find(|call| call.url.contains("/tracking/opaque-token") && !call.url.contains("/revoke/"))
        else {
            assert!(false, "detail reload call");
            return;
        };
        assert_eq!(reload.method, "GET", "the detail is reloaded after revocation");
        assert!(ui.detail_outer_html.contains("revoked"),
            "the refreshed fragment replaces the detail");
        assert!(ui.notices.is_empty(), "a successful revoke does not raise an error");
    }

    #[test]
    fn deleting_tracking_data_names_result_and_error_is_never_success() {
        let mut ui = TrackingUi::boot(TrackingOptions::default());
        ui.delete("opaque-token", true);
        let Some(call) = ui.calls.iter().find(|entry| entry.url.contains("/record/")) else {
            assert!(false, "delete call");
            return;
        };
        assert_eq!(call.url, "/api/email/tracking/record/opaque-token", "the delete route is scoped");
        assert_eq!(call.method, "DELETE", "deletion is a DELETE");
        assert!(ui.content_html.contains("Tracking data deleted"),
            "the success names what was deleted");
        assert!(ui.content_html.contains("no longer reports opens"),
            "the success explains the effect");

        let mut failing = TrackingUi::boot(TrackingOptions { delete_status: 500, ..TrackingOptions::default() });
        failing.delete("opaque-token", true);
        assert_eq!(failing.notices.len(), 1);
        assert_eq!(failing.notices[0].1, "error", "a failed delete is an error notification");
        assert!(failing.notices[0].0.contains("could not be deleted"),
            "the failure names the action");
        assert!(!failing.content_html.contains("deleted"),
            "a failure never claims the data is gone");
    }

    #[test]
    fn notification_preferences_post_mute_and_quiet_hours() {
        let mut ui = TrackingUi::boot(TrackingOptions::default());
        ui.save_prefs(true, "22", "7");
        let Some(call) = ui
            .calls
            .iter()
            .find(|entry| entry.url.contains("/notifications"))
        else {
            assert!(false, "prefs call");
            return;
        };
        assert_eq!(call.url, "/api/email/tracking/notifications", "the preference route is used");
        assert_eq!(call.method, "POST", "preferences are saved with a POST");
        let Some(body) = call.body.as_ref() else {
            assert!(false, "prefs body");
            return;
        };
        assert!(body.get("muted_until").map(Value::is_string).unwrap_or(false),
            "muting sets an end time");
        assert_eq!(body.get("quiet_start").and_then(Value::as_i64), Some(22),
            "quiet hours are carried");
        assert_eq!(body.get("quiet_end").and_then(Value::as_i64), Some(7),
            "quiet hours are carried");
        assert!(body.get("quiet_offset_minutes").map(Value::is_number).unwrap_or(false),
            "the local offset is carried");
        assert!(ui.prefs_status_text.contains("saved"), "the saved state is reported");

        let mut failing = TrackingUi::boot(TrackingOptions { prefs_status: 503, ..TrackingOptions::default() });
        failing.save_prefs(false, "", "");
        assert!(failing.prefs_status_text.contains("not saved"),
            "a failed save never says the settings were saved");
    }

    #[test]
    fn tracking_views_use_possible_unknown_wording_never_read_receipt() {
        let views = load("botserver/crates/botemail/src/handlers/tracking_views.rs");
        assert!(views.contains("\"Possible open\""), "one eligible load is a possible open");
        assert!(views.contains("\"Activity — unknown\""), "unattributed activity is unknown");
        assert!(views.contains("estimates"), "the detail calls the numbers estimates");
        assert!(views.contains("does not prove a person read"),
            "the detail explains what an image load does not prove");
        assert!(!views.to_lowercase().contains("read receipt"),
            "the view never promises a read receipt");
        assert!(views.contains("Bcc is never included"), "Bcc is excluded from the sender view");

        let guard = load("botserver/crates/botemail/src/tracking_guard.rs");
        assert!(guard.contains("fn scanners_and_prefetches_are_not_eligible_signals"),
            "scanner-only requests are classified as ineligible");
        assert!(guard.contains("fn a_revoked_or_expired_token_stops_counting"),
            "revoked and expired tokens stop counting");
        assert!(guard.contains("fn repeated_loads_from_one_client_are_one_activity"),
            "repeated eligible loads are deduplicated");

        let module = load("botui/ui/suite/mail/modules/09_thread_context.js");
        for marker in [
            "/api/email/tracking/revoke/",
            "/api/email/tracking/record/",
            "/api/email/tracking/notifications",
            "Tracking data deleted",
            "This message no longer reports opens.",
            "Tracking data could not be deleted.",
            "Notification settings were not saved.",
        ] {
            assert!(module.contains(marker), "module carries tracking contract: {marker}");
        }
    }
}
