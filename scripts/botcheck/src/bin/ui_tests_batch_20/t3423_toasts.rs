//! Assertions for the #3423/#3668 GBToasts port.

use super::common::{check, regex, suite_file, translate};
use super::t3423_toast_model::*;

#[test]
fn issue_3423_live_region_and_coalescing() {
    let mut toaster = Toaster::new();
    toaster.show("Saved", "The document was saved", "success", None, None);
    let Some(polite) = toaster.region("gb-toast-live-polite") else {
        assert!(false, "polite region");
        return;
    };
    let Some(assertive) = toaster.region("gb-toast-live-assertive") else {
        assert!(false, "assertive region");
        return;
    };
    check(polite.get_attribute("aria-live") == Some("polite"), "polite region");
    check(assertive.get_attribute("aria-live") == Some("assertive"), "assertive region");
    let nodes = toaster.toast_nodes();
    check(!nodes.is_empty(), "visible toast created");
    check(
        nodes[0].get_attribute("role").is_none(),
        "visible toast carries no live role",
    );

    let mut coalesce = Toaster::new();
    let first = coalesce.show("Save failed", "Disk full", "error", None, None);
    let second = coalesce.show("Save failed", "Disk full", "error", None, None);
    check(first.is_some() && second.as_deref() == first.as_deref(), "same toast reused");
    check(coalesce.toast_nodes().len() == 1, "one visible toast");
    let id = first.unwrap_or_default();
    let count = coalesce.toast_text_of_body_count(&id).unwrap_or("");
    check(count.contains('2'), "repeat count shown");
    coalesce.flush(1);
    check(
        coalesce.live_writes("gb-toast-live-assertive", "Save failed: Disk full") == 1,
        "the live region receives the message exactly once",
    );
}

#[test]
fn issue_3423_announce_deduplicates_live_messages() {
    let mut toaster = Toaster::new();
    check(toaster.announce("Document saved", "info"), "first announcement queued");
    check(!toaster.announce("Document saved", "info"), "duplicate suppressed");
    toaster.flush(1);
    check(
        toaster.live_writes("gb-toast-live-polite", "Document saved") == 1,
        "polite region written once",
    );
    toaster.flush(2);
    check(toaster.announce("Disk full", "error"), "error announcement queued");
    check(!toaster.announce("Disk full", "error"), "duplicate error suppressed");
    toaster.flush(1);
    check(
        toaster.live_writes("gb-toast-live-assertive", "Disk full") == 1,
        "assertive region written once",
    );
}

#[test]
fn issue_3423_persistence_and_retry_outcomes() {
    let mut toaster = Toaster::new();
    let id = toaster
        .show_with_retry("Upload failed", "The server rejected the file", "error", RetryBehavior::Return(true))
        .unwrap_or_default();
    let Some(error) = toaster.toast_node(&id).cloned() else {
        assert!(false, "expected toast node");
        return;
    };
    check(error.get_attribute("data-gb-toast-persistent").as_deref() == Some("true"), "error persists");
    check(error.retry_button, "retry button rendered");
    toaster.click_retry(&id);
    check(toaster.retry_calls == 1, "retry invoked");
    let saved_id = toaster.show("Saved", "All good", "success", None, None).unwrap_or_default();
    let Some(success) = toaster.toast_node(&saved_id).cloned() else {
        assert!(false, "expected toast node");
        return;
    };
    check(
        success.get_attribute("data-gb-toast-persistent").as_deref() == Some("false"),
        "success is transient",
    );

    let mut failed = Toaster::new();
    let failed_id = failed
        .show_with_retry("Upload failed", "The server rejected the file", "error", RetryBehavior::Return(false))
        .unwrap_or_default();
    failed.click_retry(&failed_id);
    check(failed.retry_calls == 1, "retry attempted");
    let Some(button) = failed.toast_node(&failed_id).cloned() else {
        assert!(false, "expected toast node");
        return;
    };
    check(button.retry_disabled, "control disabled while retrying");
    check(button.retry_busy.as_deref() == Some("true"), "control reports busy while retrying");
    failed.drain_microtasks();
    let Some(recovered) = failed.toast_node(&failed_id).cloned() else {
        assert!(false, "expected toast node");
        return;
    };
    check(!recovered.retry_disabled, "failed retry re-enables the control");
    check(recovered.retry_busy.is_none(), "failed retry clears aria-busy");
    check(recovered.in_dom, "toast stays recoverable");
    failed.click_retry(&failed_id);
    check(failed.retry_calls == 2, "a recovered control can retry again");
    failed.drain_microtasks();
    let Some(again) = failed.toast_node(&failed_id).cloned() else {
        assert!(false, "expected toast node");
        return;
    };
    check(!again.retry_disabled && again.retry_busy.is_none(), "second attempt also recovers");
}

#[test]
fn issue_3423_throwing_rejecting_and_successful_retry() {
    let mut toaster = Toaster::new();
    let thrown = toaster
        .show_with_retry("Upload failed", "offline", "error", RetryBehavior::Throw)
        .unwrap_or_default();
    toaster.click_retry(&thrown);
    let Some(after_throw) = toaster.toast_node(&thrown).cloned() else {
        assert!(false, "expected toast node");
        return;
    };
    check(!after_throw.retry_disabled, "synchronous throw re-enables the control");
    check(after_throw.retry_busy.is_none(), "synchronous throw clears aria-busy");

    let rejected = toaster
        .show_with_retry("Upload failed", "The upload timed out", "error", RetryBehavior::Reject)
        .unwrap_or_default();
    toaster.click_retry(&rejected);
    let Some(busy) = toaster.toast_node(&rejected).cloned() else {
        assert!(false, "expected toast node");
        return;
    };
    check(busy.retry_busy.as_deref() == Some("true"), "rejected retry starts busy");
    toaster.drain_microtasks();
    let Some(after_reject) = toaster.toast_node(&rejected).cloned() else {
        assert!(false, "expected toast node");
        return;
    };
    check(!after_reject.retry_disabled, "rejected retry re-enables the control");
    check(after_reject.retry_busy.is_none(), "rejected retry clears aria-busy");
    check(after_reject.in_dom, "rejected retry keeps the toast");

    let success_id = toaster
        .show_with_retry("Upload failed", "will succeed", "error", RetryBehavior::Return(true))
        .unwrap_or_default();
    toaster.click_retry(&success_id);
    let Some(before) = toaster.toast_node(&success_id).cloned() else {
        assert!(false, "expected toast node");
        return;
    };
    check(before.retry_busy.as_deref() == Some("true"), "successful retry starts busy");
    toaster.drain_microtasks();
    let Some(after) = toaster.toast_node(&success_id).cloned() else {
        assert!(false, "expected toast node");
        return;
    };
    check(after.retry_busy.is_none(), "successful retry clears aria-busy");
    check(after.retry_disabled, "successful retry stays disabled");
    check(after.class_name.contains("gb-toast-out"), "toast begins dismissing");
    toaster.flush(4);
    let Some(gone) = toaster.toast_node(&success_id).cloned() else {
        assert!(false, "expected toast node");
        return;
    };
    check(!gone.in_dom, "toast removed after the retry succeeds");
}

#[test]
fn issue_3668_legacy_toast_stacks_removed() {
    let settings = suite_file("settings/main/01_state.js");
    let tax = suite_file("tax/tax.js");
    let kit = suite_file("js/gb-app-kit.js");
    let html = suite_file("tax/tax.html");
    check(!settings.contains("document.querySelector(\".toast\")"), "settings .toast lookup removed");
    check(!settings.contains("toast.className = \"toast toast-\""), "settings toast builder removed");
    check(!settings.contains("}, 3000);"), "settings 3s timer removed");
    check(regex(r"window\.GBToasts\.show\(").is_match(&settings), "settings delegates to GBToasts");
    check(!tax.contains("document.getElementById('toast')"), "tax #toast write removed");
    check(!tax.contains("toast.className = `toast ${type} show`"), "tax restyle removed");
    check(!tax.contains("toast.classList.remove('show')"), "tax fade timer removed");
    check(regex(r"window\.GBToasts\.show\(").is_match(&tax), "tax delegates to GBToasts");
    check(!html.contains("id=\"toast\""), "tax.html #toast region removed");
    let toast_script = html.find("/suite/js/gb-toasts.js");
    let tax_script = html.find("/suite/tax/tax.js");
    check(
        toast_script.is_some() && tax_script.is_some() && toast_script < tax_script,
        "tax.html loads GBToasts before tax.js",
    );
    check(!kit.contains("position:fixed;top:16px;right:16px"), "app-kit fixed overlay removed");
    check(!kit.contains("type === \"error\" ? \"#ef4444\" : \"#22c55e\""), "app-kit red/green paint removed");
    check(!kit.contains("el.style.opacity = \"0\""), "app-kit fade timer removed");
    check(regex(r"global\.GBToasts\.show\(").is_match(&kit), "app-kit delegates to GBToasts");
    let toast_source = suite_file("js/gb-toasts.js");
    for needle in [
        "function announce(text, kind)",
        "recentAnnouncements",
        "function bumpToast(toast)",
        "gb-toast-retry",
        "function persist()",
        "window.GBToasts = GBToasts;",
    ] {
        check(toast_source.contains(needle), &format!("gb-toasts.js lost contract: {needle}"));
    }
}

#[test]
fn issue_3668_settings_and_appkit_feed_shared_toasts() {
    let mut settings = Toaster::new();
    let title = translate("settings-title", Some("Settings"), &[]);
    settings.show(&title, "Disk full", "error", None, None);
    let error_id = settings.toast_nodes()[0].id.clone();
    let Some(error) = settings.toast_node(&error_id).cloned() else {
        assert!(false, "expected toast node");
        return;
    };
    check(error.class_name.contains("gb-toast-error"), "the error kind is carried through");
    check(error.get_attribute("data-gb-toast-persistent").as_deref() == Some("true"), "error persists");
    settings.flush(12);
    check(settings.toast_node(&error_id).map(|t| t.in_dom).unwrap_or(false),
        "the error toast survives the dismiss timers");
    settings.show(&title, "Disk full", "error", None, None);
    check(settings.toast_nodes().len() == 1, "an identical error is coalesced");
    let count = settings.toast_text_of_body_count(&error_id).unwrap_or("");
    check(count.contains('2'), "the repeat count is updated");
    let saved_id = settings.show(&title, "Saved", "success", None, None).unwrap_or_default();
    let Some(saved) = settings.toast_node(&saved_id).cloned() else {
        assert!(false, "expected toast node");
        return;
    };
    check(saved.get_attribute("data-gb-toast-persistent").as_deref() == Some("false"), "success is transient");
    settings.flush(12);
    check(!settings.toast_node(&saved_id).map(|t| t.in_dom).unwrap_or(true), "a success toast still dismisses");

    let mut kit = Toaster::new();
    let app_id = "retail";
    let mut chars = app_id.chars();
    let feedback_title = match chars.next() {
        Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
        None => "App".to_string(),
    };
    kit.show(&feedback_title, "Disk full", "error", None, None);
    let nodes = kit.toast_nodes();
    check(nodes.len() == 1, "app feedback becomes one GBToasts toast");
    check(nodes[0].class_name.contains("gb-toast-error"), "app errors keep the error kind");
    check(nodes[0].get_attribute("data-gb-toast-persistent").as_deref() == Some("true"), "app errors persist");
    check(!kit.legacy_feedback_created, "the legacy per-app overlay is not created");
    let id = nodes[0].id.clone();
    kit.flush(12);
    check(kit.toast_node(&id).map(|t| t.in_dom).unwrap_or(false), "the app error toast survives the timers");
}
