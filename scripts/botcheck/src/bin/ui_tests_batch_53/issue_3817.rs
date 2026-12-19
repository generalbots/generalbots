use super::support::{
    parse_addresses, require_absent, require_match, require_text, suite, ChipModel,
};
use std::collections::BTreeMap;

fn restore_with_cc_bcc() -> ChipModel {
    let mut composer = ChipModel::new();
    assert_eq!(composer.cc_row_display, "none");
    composer.set_values(
        "ana@example.com",
        "carla@example.com, dave@example.com",
        "erik@example.com",
    );
    composer
}

fn assert_payload_matches_visible(composer: &ChipModel, label: &str) -> BTreeMap<String, String> {
    let data = composer.payload();
    for field in ["to", "cc", "bcc"] {
        let visible = composer.visible_chips(field);
        assert_eq!(
            composer.chips(field),
            visible,
            "{label}: every {field} chip is visible (no hidden recipient)"
        );
        let payload = data.get(field).map(String::as_str);
        assert_eq!(
            parse_addresses(payload),
            visible,
            "{label}: the {field} payload equals the visible chips"
        );
        assert_eq!(
            parse_addresses(Some(&composer.value_for(field))),
            visible,
            "{label}: valueFor({field}) equals the visible chips"
        );
    }
    data
}

#[test]
fn source_reveals_the_cc_bcc_row_whenever_a_field_holds_chips() {
    let source = suite("mail/modules/06b_recipient_chips.js");
    require_text(
        &source,
        "function revealRow(field)",
        "chip module walks to the cc-bcc row",
    );
    require_match(
        &source,
        r#"indexOf\(" cc-bcc "\) < 0"#,
        "revealRow finds the shared Cc/Bcc row",
    );
    require_text(
        &source,
        r#"node.style.display = "flex""#,
        "revealRow opens the shared row",
    );
    require_text(
        &source,
        "if (state[field].length) revealRow(field);",
        "render reveals the row whenever the field has chips",
    );
    require_text(
        &source,
        "host.replaceChildren();",
        "render rebuilds every chip node",
    );
    require_text(
        &source,
        "host.appendChild(chipNode(field, chip));",
        "every model chip gets a visible node",
    );
    require_text(
        &source,
        r#"move.className = "recipient-chip-move";"#,
        "chip carries its own move control",
    );
    require_text(
        &source,
        r#"remove.className = "recipient-chip-remove";"#,
        "chip carries its own remove control",
    );
    require_text(
        &source,
        "function setValues(values) {",
        "restore entry point",
    );
    require_text(
        &source,
        "splitTokens(values && values[field] || \"\").forEach",
        "restore feeds raw tokens into the chip model",
    );
    require_text(
        &source,
        "function removeChip(field, email, announce)",
        "removal updates the model and rerenders",
    );
    require_absent(
        &source,
        r#"style\.display = "block""#,
        "no alternative hidden row style",
    );
}

#[test]
fn restoring_to_cc_bcc_renders_every_chip_in_the_visible_row() {
    let composer = restore_with_cc_bcc();
    assert_eq!(
        composer.cc_row_display, "flex",
        "the Cc/Bcc row is revealed because it holds restored recipients"
    );
    assert_eq!(composer.chips("to"), vec!["ana@example.com"]);
    assert_eq!(
        composer.chips("cc"),
        vec!["carla@example.com", "dave@example.com"],
        "both Cc recipients are restored as chips"
    );
    assert_eq!(composer.chips("bcc"), vec!["erik@example.com"]);
    for email in [
        "ana@example.com",
        "carla@example.com",
        "dave@example.com",
        "erik@example.com",
    ] {
        let field = if email == "ana@example.com" {
            "to"
        } else if email == "erik@example.com" {
            "bcc"
        } else {
            "cc"
        };
        assert!(
            composer.visible_chips(field).iter().any(|item| item == email),
            "{email} is visible and therefore removable"
        );
    }
    assert!(composer.raw_inputs[0].is_empty());
    assert!(
        composer.raw_inputs[1].is_empty(),
        "Cc lives in chips, not in the raw input"
    );
    assert!(
        composer.raw_inputs[2].is_empty(),
        "Bcc lives in chips, not in the raw input"
    );
}

#[test]
fn payload_equals_visible_chips_after_restore() {
    let composer = restore_with_cc_bcc();
    let data = assert_payload_matches_visible(&composer, "restored draft");
    assert_eq!(
        parse_addresses(data.get("cc").map(String::as_str)),
        vec!["carla@example.com", "dave@example.com"],
        "Cc reaches the payload exactly once"
    );
    assert_eq!(
        parse_addresses(data.get("bcc").map(String::as_str)),
        vec!["erik@example.com"],
        "Bcc reaches the payload"
    );
}

#[test]
fn removing_a_restored_cc_chip_drops_it_from_the_payload() {
    let mut composer = restore_with_cc_bcc();
    composer.remove("cc", "dave@example.com");
    assert_eq!(composer.chips("cc"), vec!["carla@example.com"]);
    let data = assert_payload_matches_visible(&composer, "after removing one Cc");
    assert_eq!(
        parse_addresses(data.get("cc").map(String::as_str)),
        vec!["carla@example.com"]
    );
    assert!(
        !data
            .get("cc")
            .map(|value| value.contains("dave@example.com"))
            .unwrap_or(false),
        "the removed address does not survive anywhere in the payload"
    );
}

#[test]
fn removing_the_restored_bcc_chip_drops_the_bcc_field() {
    let mut composer = restore_with_cc_bcc();
    composer.remove("bcc", "erik@example.com");
    assert!(composer.chips("bcc").is_empty());
    let data = assert_payload_matches_visible(&composer, "after removing Bcc");
    assert!(
        !data.contains_key("bcc"),
        "an empty Bcc does not travel in the payload"
    );
}

#[test]
fn clearing_every_cc_bcc_chip_leaves_no_hidden_recipient() {
    let mut composer = restore_with_cc_bcc();
    for email in [
        "dave@example.com",
        "carla@example.com",
        "erik@example.com",
    ] {
        let field = if email == "erik@example.com" {
            "bcc"
        } else {
            "cc"
        };
        composer.remove(field, email);
    }
    assert!(composer.chips("cc").is_empty());
    assert!(composer.chips("bcc").is_empty());
    let data = assert_payload_matches_visible(&composer, "after clearing Cc/Bcc");
    assert!(!data.contains_key("cc"));
    assert!(!data.contains_key("bcc"));
    assert_eq!(
        parse_addresses(data.get("to").map(String::as_str)),
        vec!["ana@example.com"]
    );
}

#[test]
fn fresh_composer_keeps_row_collapsed_until_it_holds_a_chip() {
    let mut composer = ChipModel::new();
    assert_eq!(
        composer.cc_row_display, "none",
        "an empty composer does not open the Cc/Bcc row on init"
    );
    composer.add_token("cc", "carla@example.com", "manual");
    assert_eq!(
        composer.cc_row_display, "flex",
        "adding a Cc chip reveals the row that holds it"
    );
}
