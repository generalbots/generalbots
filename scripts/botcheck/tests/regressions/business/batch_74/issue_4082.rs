use super::common::{read, require_match, require_text, suite, LOCALES};
use super::people_contacts::{Card, Person};
use super::people_store::PeopleStore;

fn shared_card_count(cards: &[Card]) -> usize {
    cards.iter().filter(|card| card.shared_badge).count()
}

fn duplicate_card_count(cards: &[Card]) -> usize {
    cards.iter().filter(|card| card.duplicate_badge).count()
}

fn card_ids(cards: &[Card]) -> Vec<String> {
    cards.iter().map(|card| card.id.clone()).collect()
}

fn ana() -> Person {
    Person::new("101", "Ana", "Lago", "team@example.invalid", "11002")
}

fn rui() -> Person {
    Person::new("102", "Rui", "Silva", "team@example.invalid", "11008")
}

#[test]
fn people_shared_team_email() {
    let helpers = suite("people/modules/people-state/01_state_helpers.js");
    require_text(
        &helpers,
        "const haystack = [c.firstName, c.lastName, c.email, c.company, c.title, c.jobTitle]",
        "type-ahead filters the directory locally",
    );
    let actions = suite("people/modules/people-state/04_profile_actions.js");
    for needle in [
        "function identityKey(contact)",
        "return JSON.stringify([first, last, email, phones]);",
        "function dedupeContacts(list)",
        "function duplicateRecords(contact)",
        "Possible duplicate of {names}",
    ] {
        require_text(&actions, needle, "people identity contract");
    }
    let directory = suite("people/modules/people-state/02_contacts.js");
    require_text(
        &directory,
        "scope.dedupeContacts(normalized)",
        "directory load uses identity dedupe",
    );
    let io = suite("people/modules/people-io.js");
    require_text(
        &io,
        "const key = scope.contactIdentityKey(contact);",
        "CSV import dedupes by full identity",
    );
    require_text(
        &io,
        "const result = await scope.createDirectoryContact(toSnakeBody(data));",
        "CSV import creates a new person on a shared mailbox",
    );

    let mut store = PeopleStore::new(vec![ana(), rui()]);
    store.load();
    assert_eq!(
        store.directory_all.len(),
        2,
        "directoryAll keeps both people on the shared mailbox"
    );
    assert_eq!(
        store.contacts.len(),
        2,
        "contacts keeps both people instead of folding one into a duplicate"
    );
    let cards = store.cards("");
    assert_eq!(cards.len(), 2, "the rendered list shows two rows");
    let ids = card_ids(&cards);
    assert!(
        ids.contains(&"101".to_string()) && ids.contains(&"102".to_string()),
        "each person gets a separate profile action"
    );
    assert_eq!(
        duplicate_card_count(&cards),
        0,
        "a shared mailbox is not labelled as a duplicate"
    );
    assert_eq!(
        shared_card_count(&cards),
        2,
        "both rows are labelled with the shared address"
    );
    assert_eq!(
        store.duplicate_index.get("101"),
        Some(&"101".to_string()),
        "the secondary index keeps Ana's stable id"
    );
    assert_eq!(
        store.duplicate_index.get("102"),
        Some(&"102".to_string()),
        "the secondary index keeps Rui's stable id"
    );

    let rui_view = store.show_contact("102");
    assert!(
        matches!(&rui_view, Some(view) if view.name.contains("Rui Silva")),
        "opening id 102 shows Rui, not the first row"
    );
    if let Some(view) = rui_view {
        assert!(
            view.detail_text.contains("11008"),
            "Rui's profile keeps his own phone number"
        );
        assert!(
            view.shared_badge,
            "Rui's profile labels the shared address"
        );
        assert!(
            view.merge_hidden,
            "a shared mailbox offers no merge action for Rui"
        );
    }
    let ana_view = store.show_contact("101");
    assert!(
        matches!(&ana_view, Some(view) if view.name.contains("Ana Lago")),
        "opening id 101 shows Ana, not Rui"
    );
    if let Some(view) = ana_view {
        assert!(
            view.detail_text.contains("11002"),
            "Ana's profile keeps her own phone number"
        );
    }

    store.set_rows(vec![rui(), ana()]);
    store.load();
    let match_lago = store.cards("lago");
    assert_eq!(
        match_lago.len(),
        1,
        "surname search finds Ana after the directory order is reversed"
    );
    assert_eq!(
        match_lago.first().map(|card| card.id.as_str()),
        Some("101"),
        "surname search finds Ana after the directory order is reversed"
    );
    store.show_contact("101");
    assert_eq!(
        store
            .current_contact
            .as_ref()
            .map(|contact| contact.id.as_str()),
        Some("101"),
        "the reversed-order search opens Ana's profile id"
    );
    let match_silva = store.cards("silva");
    assert_eq!(
        match_silva.len(),
        1,
        "surname search finds Rui after the directory order is reversed"
    );
    assert_eq!(
        match_silva.first().map(|card| card.id.as_str()),
        Some("102"),
        "surname search finds Rui after the directory order is reversed"
    );
    store.show_contact("102");
    assert_eq!(
        store
            .current_contact
            .as_ref()
            .map(|contact| contact.id.as_str()),
        Some("102"),
        "the reversed-order search opens Rui's profile id"
    );

    let mut edges = PeopleStore::new(Vec::new());
    edges.load();
    edges.set_rows(vec![
        Person::new("201", "Ana", "Lago", "team@example.invalid", "11002"),
        Person::new("202", "Ana", "Lago", "team@example.invalid", "11008"),
    ]);
    edges.load();
    assert_eq!(
        edges.contacts.len(),
        2,
        "equal names with conflicting phones stay separate"
    );
    assert_eq!(
        duplicate_card_count(&edges.cards("")),
        0,
        "conflicting phone numbers are not declared identical"
    );
    assert_eq!(
        edges.duplicate_index.get("201"),
        Some(&"201".to_string()),
        "conflicting-phone ids stay stable in the secondary index"
    );
    assert_eq!(
        edges.duplicate_index.get("202"),
        Some(&"202".to_string()),
        "conflicting-phone ids stay stable in the secondary index"
    );

    edges.set_rows(vec![
        Person::new("301", "", "", "team@example.invalid", "11002"),
        Person::new("302", "Ana", "Lago", "team@example.invalid", "11002"),
    ]);
    edges.load();
    assert_eq!(
        edges.contacts.len(),
        2,
        "a row without a name is neither dropped nor merged into a named person"
    );
    assert_eq!(
        edges.directory_all.len(),
        2,
        "a row without a name is neither dropped nor merged into a named person"
    );

    edges.set_rows(vec![
        Person::new("401", "Ana", "Lago", "team@example.invalid", "11002"),
        Person::new(
            "402",
            "  Ana ",
            " LAGO ",
            " TEAM@example.invalid ",
            "+1 (1002)",
        ),
        Person::new("403", "Ana", "Lago", "team@example.invalid", "11002"),
    ]);
    edges.load();
    assert_eq!(
        edges.contacts.len(),
        1,
        "case, whitespace and phone formatting variants collapse to one row"
    );
    let primary = edges.contacts.first().cloned();
    assert_eq!(
        primary.as_ref().map(|contact| contact.id.as_str()),
        Some("401"),
        "case, whitespace and phone formatting variants collapse to one row"
    );
    if let Some(contact) = &primary {
        assert!(
            contact.duplicate_ids.contains(&"402".to_string())
                && contact.duplicate_ids.contains(&"403".to_string()),
            "the genuinely repeated records stay available for duplicate review"
        );
    }
    assert_eq!(
        edges.duplicate_index.get("402"),
        Some(&"401".to_string()),
        "duplicate ids resolve to the primary in the secondary index"
    );
    assert_eq!(
        edges.duplicate_index.get("403"),
        Some(&"401".to_string()),
        "duplicate ids resolve to the primary in the secondary index"
    );
    assert_eq!(
        duplicate_card_count(&edges.cards("")),
        1,
        "only an exact identity match shows the duplicate badge"
    );
    let merged_view = edges.show_contact("401");
    assert!(
        merged_view.is_some(),
        "the primary duplicate opens its profile"
    );
    if let Some(view) = merged_view {
        assert!(
            !view.merge_hidden,
            "an exact duplicate offers the explicit merge action"
        );
        assert!(
            view.detail_text.contains("Possible duplicate"),
            "the profile explains the duplicate review"
        );
    }

    let mut imported = PeopleStore::new(vec![ana(), rui()]);
    imported.load();
    let csv = "first name,last name,email,phone\nNina,Costa,team@example.invalid,11009\nAna,Lago,team@example.invalid,11002";
    imported.import_csv(csv);
    assert_eq!(
        imported.posts.len(),
        1,
        "import creates only the new person on the shared mailbox"
    );
    if let Some(post) = imported.posts.first() {
        assert_eq!(post.first_name, "Nina", "import posts Nina");
        assert_eq!(post.phone, "11009", "import posts Nina's phone");
    }
    assert_eq!(
        imported.rows.len(),
        3,
        "import keeps the repeated Ana row out of the directory"
    );
    assert_eq!(
        imported.contacts.len(),
        3,
        "the refreshed directory shows Nina beside Ana and Rui"
    );
    let nina = imported
        .contacts
        .iter()
        .find(|contact| contact.first_name == "Nina")
        .cloned();
    assert!(
        nina.as_ref().map(|contact| contact.shared_email) == Some(true),
        "Nina is labelled with the shared address after import"
    );

    let english = read("botlib/locales/en/contacts.ftl");
    let portuguese = read("botlib/locales/pt-BR/contacts.ftl");
    require_match(
        &english,
        r"(?m)^people-shared-address = .+",
        "English defines people-shared-address",
    );
    require_match(
        &english,
        r"(?m)^people-existing-contact = .+",
        "English defines people-existing-contact",
    );
    for locale in LOCALES {
        let catalog = read(&format!("botlib/locales/{locale}/contacts.ftl"));
        require_match(
            &catalog,
            r"(?m)^people-shared-address = .+",
            "locale carries people-shared-address",
        );
        require_match(
            &catalog,
            r"(?m)^people-existing-contact = .+",
            "locale carries people-existing-contact",
        );
    }
    let english_line = english
        .lines()
        .find(|line| line.starts_with("people-shared-address = "));
    let portuguese_line = portuguese
        .lines()
        .find(|line| line.starts_with("people-shared-address = "));
    assert!(
        english_line.is_some() && portuguese_line.is_some() && english_line != portuguese_line,
        "pt-BR carries its own shared-address label"
    );
    let english_pos = english.find("people-shared-address = ");
    let portuguese_pos = portuguese.find("people-shared-address = ");
    assert!(
        english_pos.is_some() && portuguese_pos.is_some() && english_pos != portuguese_pos,
        "pt-BR carries its own shared-address label"
    );
}
