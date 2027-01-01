//! #4309 — People contact address entry and profiles that share a mailbox.

use super::common::{read, require_absent, require_text, suite};
use super::people_contacts::Person;
use super::people_merge::MergePreviewApp;
use super::people_store::PeopleStore;

fn section<'a>(text: &'a str, start: &str, end: &str) -> &'a str {
    let Some(from) = text.find(start) else {
        return "";
    };
    let rest = &text[from..];
    match rest.find(end) {
        Some(to) => &rest[..to],
        None => rest,
    }
}

fn complete_local_part(value: &str, domain: &str) -> String {
    let token = value.trim();
    if token.is_empty() || token.chars().any(char::is_whitespace) {
        return token.to_string();
    }
    if let Some(at) = token.rfind('@') {
        if at + 1 < token.len() {
            return token.to_string();
        }
        let local = &token[..at];
        return if local.is_empty() {
            token.to_string()
        } else {
            format!("{local}@{domain}")
        };
    }
    format!("{token}@{domain}")
}

#[test]
fn people_contact_email_entry_4309() {
    let helper = suite("js/people-address.js");
    require_text(
        &helper,
        "input.getAttribute(\"data-people-address-bound\")",
        "address binding reads the bound marker safely",
    );
    require_text(
        &helper,
        "input.setAttribute(\"data-people-address-bound\", \"1\")",
        "address binding writes the bound marker with setAttribute",
    );
    require_absent(
        &helper,
        r"input\.dataset\s*=",
        "address binding never assigns the read-only native dataset property",
    );
    require_text(
        &helper,
        "event.preventDefault()",
        "Enter completion keeps the contact dialog open",
    );

    let bind = suite("people/people-address-bind.js");
    require_text(&bind, "getElementById(\"contact-form\")", "People binds the contact form");
    require_text(&bind, "input[name=\"email\"]", "only the contact email input is bound");
    require_text(&bind, "htmx:afterSwap", "the binding survives HTMX swaps");
    require_absent(&bind, "adv-search-email", "the search filter is not treated as an address field");

    let html = suite("people/people.html");
    let helper_at = html.find("/suite/js/people-address.js");
    let bind_at = html.find("/suite/people/people-address-bind.js");
    assert!(
        matches!((helper_at, bind_at), (Some(helper), Some(bind)) if helper < bind),
        "People loads the shared helper before the contact binding",
    );
    require_text(&html, "id=\"adv-search-email\"", "the search filter stays in the filter form");
    require_text(&html, "name=\"email\"", "the contact form carries the email input");

    let entered = complete_local_part("eric", "example.org");
    assert_eq!(entered, "eric@example.org", "a bare local part completes once");
    assert_eq!(
        complete_local_part(&entered, "example.org"),
        entered,
        "blur after Enter does not rewrite the completed address",
    );
    assert_eq!(
        complete_local_part("ana@other.example", "example.org"),
        "ana@other.example",
        "a full external address stays unchanged",
    );
}

#[test]
fn people_shared_mailbox_profiles_4309() {
    let mut store = PeopleStore::new(vec![
        Person::new("101", "Ana", "Lago", "team@example.invalid", "11002"),
        Person::new("102", "Rui", "Silva", "team@example.invalid", "11008"),
    ]);
    store.load();
    assert_eq!(store.contacts.len(), 2, "a shared mailbox keeps both people separate");
    assert_eq!(
        store.duplicate_index.get("101"),
        Some(&"101".to_string()),
        "the first person keeps their own id",
    );
    assert_eq!(
        store.duplicate_index.get("102"),
        Some(&"102".to_string()),
        "the second person keeps their own id",
    );
    let cards = store.cards("");
    assert_eq!(cards.len(), 2, "both people are listed");
    assert!(cards.iter().all(|card| card.shared_badge), "both rows carry the shared-address badge");
    assert!(cards.iter().all(|card| !card.duplicate_badge), "different names and phones are not duplicates");
    let lago = store.cards("lago");
    assert_eq!(
        lago.first().map(|card| card.id.as_str()),
        Some("101"),
        "surname search finds Ana",
    );
    let silva = store.cards("silva");
    assert_eq!(
        silva.first().map(|card| card.id.as_str()),
        Some("102"),
        "surname search finds Rui",
    );
    let ana = store.show_contact("101");
    assert!(
        matches!(&ana, Some(view) if view.name.contains("Ana Lago") && view.phone == "11002" && view.merge_hidden),
        "Ana's profile keeps her id, name and phone",
    );
    let rui = store.show_contact("102");
    assert!(
        matches!(&rui, Some(view) if view.name.contains("Rui Silva") && view.phone == "11008" && view.merge_hidden),
        "Rui's profile keeps his id, name and phone",
    );

    let create = suite("people/modules/people-state/01_state_helpers.js");
    require_text(
        &create,
        "API_BASE + \"?dedupe=person\"",
        "People creation asks for full-person deduplication",
    );
    let contacts = read("botserver/crates/botxrm/src/handlers/contacts.rs");
    require_text(&contacts, "ContactDedupe::Person =>", "the backend has an explicit person dedupe mode");
    require_text(&contacts, "find_person(", "person creation uses the full signature lookup");
    require_text(&contacts, "StatusCode::OK, Json(found)", "an exact match returns the existing record");
    require_text(&contacts, "StatusCode::CREATED, Json(contact)", "a distinct person is created as new");
    let identity = read("botserver/crates/botxrm/src/handlers/contact_identity.rs");
    for needle in [
        "normalized_name",
        "normalized_phones",
        "coalesce(first_name",
        "coalesce(last_name",
        "coalesce(email",
        "coalesce(phone",
        "coalesce(mobile",
    ] {
        require_text(&identity, needle, "person matching compares the complete identity");
    }
}

#[test]
fn people_edit_and_duplicate_review_scope_4309() {
    let actions = suite("people/modules/people-state/04_profile_actions.js");
    require_text(&actions, "/suite/css/entity-chat.css", "profile handoff loads the shipped entity-chat stylesheet");
    require_absent(&actions, "/suite/js/entity-chat.css", "profile handoff has no nonexistent stylesheet");
    assert!(
        super::common::repo_root()
            .join("botui/ui/suite/css/entity-chat.css")
            .is_file(),
        "the referenced entity-chat stylesheet ships in the suite",
    );
    require_text(
        &actions,
        "trim().toLowerCase() === name &&",
        "duplicate review requires the same name and mailbox",
    );

    let profile = suite("people/modules/people-state/02b_contact_profile.js");
    require_text(
        &profile,
        "const editingId = state.currentContact ? state.currentContact.id : null;",
        "saving an edit targets the open profile id",
    );
    require_text(&profile, "saved = await apiFetch(`/${editingId}`", "the edit updates only that record id");
    require_text(&profile, "method: \"PUT\"", "the edit replaces only the edited record");
    let contacts = read("botserver/crates/botxrm/src/handlers/contacts.rs");
    let update = section(&contacts, "pub async fn update_contact", "pub async fn delete_contact");
    require_text(update, "xrm_contacts::id.eq(id)", "the update is scoped to the edited id");
    require_text(update, "xrm_contacts::branch_id.eq(branch_id)", "the update is scoped to the tenant branch");
    require_absent(update, r"diesel::delete", "editing never deletes another record");

    let dialog = suite("people/modules/people-state/07b_merge_preview_dialog.js");
    require_text(&dialog, "async function commitMerge()", "the merge dialog writes only on explicit submit");
    require_text(&dialog, "if (closer && !busy) closeDialog();", "Cancel closes without writing");

    let mut cancel_app = MergePreviewApp::new();
    assert!(cancel_app.open_merge(), "duplicate review opens");
    cancel_app.cancel_click();
    assert!(cancel_app.writes.is_empty(), "canceling duplicate review writes nothing");
    assert!(cancel_app.operation.is_none(), "canceling duplicate review leaves no operation");

    let mut merge_app = MergePreviewApp::new();
    assert!(merge_app.open_merge(), "explicit merge opens the review");
    merge_app.choose("phone", "deleted");
    merge_app.choose("notes", "joined");
    merge_app.submit();
    assert!(
        merge_app
            .writes
            .iter()
            .all(|write| write.id == "101" || write.id == "102"),
        "only the explicit merge pair is written",
    );
    assert_eq!(
        merge_app.store_phone("103"),
        Some("11012".to_string()),
        "the unrelated record stays untouched",
    );
}
