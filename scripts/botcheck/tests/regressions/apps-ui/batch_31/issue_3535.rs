#[path = "issue_3535/model.rs"]
mod model;
use crate::apps_ui::batch_31::folder_root::support::read_repo;
use model::*;
use serde_json::json;

#[cfg(test)]
mod tests {
    use super::*;

    fn boot(options: BootOptions) -> O365App {
        O365App::boot(options)
    }

    #[test]
    fn services_are_reported_honestly() {
        let booted = boot(BootOptions::default());
        let sharepoint = booted.bar_text("sharepoint");
        assert!(sharepoint.contains("Not configured on this deployment"), "got: {sharepoint}");
        assert!(!sharepoint.contains("Connected"), "an unconfigured service is not called connected");

        let drive = booted.bar_text("onedrive");
        assert!(drive.contains("Connected"), "OneDrive is connected, got: {drive}");
        assert!(drive.contains("2026-12-13T10:00:00.000Z"), "server last-sync time is shown, got: {drive}");
        assert!(drive.contains("42 items"), "the stored row count is shown, got: {drive}");

        let calendar = booted.bar_text("calendar");
        assert!(calendar.contains("Not synced by this deployment"), "got: {calendar}");
        assert!(calendar.contains("3 items"), "stored calendar rows are still counted, got: {calendar}");
        assert!(calendar.contains("Never"), "a service with no sync records no last sync, got: {calendar}");

        let teams = booted.bar_text("teams");
        assert!(teams.contains("Not connected"), "Teams reports not connected, got: {teams}");

        assert_eq!(booted.stat_values.get("stat-files").map(String::as_str), Some("42"));
        assert_eq!(booted.stat_values.get("stat-sites").map(String::as_str), Some("5"));
        assert_eq!(booted.stat_values.get("stat-events").map(String::as_str), Some("3"));

        let services = booted.settings_services_text();
        assert!(services.contains("SharePoint") && services.contains("OneDrive")
            && services.contains("Calendar") && services.contains("Teams"));
        assert!(services.contains("Not configured on this deployment"));
        assert!(services.contains("42 items"));
        assert_eq!(booted.drive_select_value, "30", "the Drive frequency comes from the connection row");
    }

    #[test]
    fn list_success_does_not_fake_connection() {
        let booted = boot(BootOptions {
            services: ServicesFixture::Payload(json!({"services": []})),
            ..BootOptions::default()
        });
        let drive = booted.bar_text("onedrive");
        assert!(!drive.contains("Connected"), "an empty service payload cannot claim a connection, got: {drive}");
        assert!(booted.settings_services_text().contains("Status unavailable"));
    }

    #[test]
    fn failed_services_request_is_unavailable() {
        let booted = boot(BootOptions {
            services: ServicesFixture::Null,
            ..BootOptions::default()
        });
        let drive = booted.bar_text("onedrive");
        assert!(!drive.contains("Connected"), "a failed services request cannot leave a connected label, got: {drive}");
        assert!(drive.contains("Status unavailable"), "the bar explains unavailable, got: {drive}");
        assert!(booted.settings_services_text().contains("Status unavailable"));
    }

    #[test]
    fn sync_reports_failure_instead_of_success_toast() {
        let mut booted = boot(BootOptions {
            sync_error: Some("OneDrive is not connected".to_string()),
            ..BootOptions::default()
        });
        booted.sync_now();
        assert!(booted
            .feedback
            .iter()
            .any(|item| item.app == "o365" && item.kind == "error" && item.message.contains("Sync did not complete")));
    }

    #[test]
    fn frequency_refusal_is_reported() {
        let mut booted = boot(BootOptions {
            sync_applied: Some(false),
            ..BootOptions::default()
        });
        booted.update_sync("calendar", 15);
        assert!(booted
            .feedback
            .iter()
            .any(|item| item.app == "o365" && item.kind == "error" && item.message.contains("not available")));
    }

    #[test]
    fn shipped_modules_keep_the_service_contract() {
        let status = read_repo("botui/ui/suite/o365/o365-status.js");
        assert!(status.contains("Not configured on this deployment"));
        assert!(status.contains("Status unavailable"));
        let app = read_repo("botui/ui/suite/o365/o365.js");
        assert!(app.contains("/api/o365/services"));
        assert!(app.contains("Sync did not complete. Check the connection and try again."));
        assert!(app.contains("This setting is not available for this service."));
    }
}
