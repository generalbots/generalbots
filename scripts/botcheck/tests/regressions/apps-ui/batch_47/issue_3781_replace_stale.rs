//! Port of `botui/ui/suite/tests/issue_3781_slides_replace_stale_offline.js` (#3781).

#[cfg(test)]
mod tests {
    use crate::apps_ui::batch_47::folder_impl_src::batch::common::read_repo;
    use crate::apps_ui::batch_47::folder_impl_src::batch::find_replace_model::FindModel;

    fn text_deck(deck_id: &str, text: &str) -> FindModel {
        let mut model = FindModel::new(deck_id);
        model.add_text_element("x0", text);
        model
    }

    #[test]
    fn replacement_typed_before_or_after_find_is_the_same() {
        let mut after = text_deck("deck-A", "EU contract");
        after.open_find("EU", "", false, true);
        assert_eq!(after.matches_len(), 1);
        after.set_replace("NEW");
        after.replace_one(0);
        assert_eq!(after.text_of_element("x0"), "NEW contract");

        let mut before = text_deck("deck-A", "EU contract");
        before.open_find("EU", "NEW", false, true);
        before.replace_one(0);
        assert_eq!(before.text_of_element("x0"), "NEW contract");
    }

    #[test]
    fn hyphen_identifier_survives_whole_word_replace_all() {
        let mut model = text_deck("deck-A", "EU EU-West");
        model.open_find("EU", "", false, true);
        assert_eq!(model.matches_len(), 1, "only standalone EU previews");
        model.set_replace("NEW");
        model.replace_all();
        assert_eq!(model.text_of_element("x0"), "NEW EU-West");
        assert!(model.status().contains("Replaced 1 item(s)"));
        model.replace_all();
        assert_eq!(model.text_of_element("x0"), "NEW EU-West");
        assert!(model.status().contains("No matches to replace"));

        let mut early = text_deck("deck-A", "EU EU-West");
        early.open_find("EU", "NEW", false, true);
        early.replace_all();
        assert_eq!(early.text_of_element("x0"), "NEW EU-West");
    }

    #[test]
    fn substring_rule_and_noop_matches_have_accurate_counts() {
        let mut substring = text_deck("deck-A", "EU EU-West");
        substring.open_find("EU", "", false, false);
        assert_eq!(substring.matches_len(), 2);
        substring.set_replace("NEW");
        substring.replace_all();
        assert_eq!(substring.text_of_element("x0"), "NEW NEW-West");
        assert!(substring.status().contains("Replaced 2 item(s)"));
        substring.replace_all();
        assert_eq!(substring.text_of_element("x0"), "NEW NEW-West");

        let mut noop = text_deck("deck-A", "EU eu");
        noop.open_find("eu", "", false, true);
        assert_eq!(noop.matches_len(), 2);
        noop.set_replace("EU");
        noop.replace_all();
        assert_eq!(noop.text_of_element("x0"), "EU EU");
        assert!(noop.status().contains("Replaced 1 item(s)"));

        let mut unchanged = text_deck("deck-A", "NEW NEW");
        unchanged.open_find("NEW", "NEW", false, true);
        unchanged.replace_all();
        assert_eq!(unchanged.text_of_element("x0"), "NEW NEW");
        assert!(unchanged.status().contains("Nothing changed"));
    }

    #[test]
    fn hyphen_rule_applies_to_notes_and_table_cells() {
        let mut model = FindModel::new("deck-A");
        model.add_text_element("x0", "EU body");
        model.add_table_element("tab0", &["EU EU-West"]);
        model.save_notes(0, &[("n1", "EU EU-West")]);
        model.open_find("EU", "", false, true);
        assert_eq!(model.matches_len(), 3);
        model.set_replace("NEW");
        model.replace_all();
        assert_eq!(model.text_of_element("x0"), "NEW body");
        assert_eq!(model.table_text("tab0", 0), "NEW EU-West");
        assert_eq!(model.note_text(0, "n1"), "NEW EU-West");
        assert!(model.status().contains("Replaced 3 item(s)"));
        model.replace_all();
        assert_eq!(model.note_text(0, "n1"), "NEW EU-West");

        let mut acented = text_deck("deck-A", "IVA IVAÇÃO");
        acented.open_find("IVA", "NEW", false, true);
        assert_eq!(acented.matches_len(), 1, "accented letters are word characters");
        acented.replace_all();
        assert_eq!(acented.text_of_element("x0"), "NEW IVAÇÃO");
    }

    #[test]
    fn changing_query_or_flags_invalidates_preview_and_stale_clicks() {
        let mut query = text_deck("deck-A", "old old new");
        query.open_find("old", "X", false, false);
        assert_eq!(query.matches_len(), 2);
        query.change_query("new");
        assert_eq!(query.matches_len(), 0);
        query.set_replace("Y");
        query.replace_all();
        assert_eq!(query.text_of_element("x0"), "old old Y");

        let mut late_query = text_deck("deck-A", "EU IVA");
        late_query.open_find("EU", "OLD", false, true);
        let late = late_query.match_at(0);
        late_query.set_find_without_dispatch("IVA");
        late_query.set_replace("NEW");
        late_query.replace_match(&late);
        assert_eq!(late_query.text_of_element("x0"), "EU IVA");
        assert_eq!(late_query.matches_len(), 1);
        late_query.replace_one(0);
        assert_eq!(late_query.text_of_element("x0"), "EU NEW");

        let mut late_replace = text_deck("deck-A", "EU contract");
        late_replace.open_find("EU", "OLD", false, true);
        let late = late_replace.match_at(0);
        late_replace.set_replace("NEW");
        late_replace.replace_match(&late);
        assert_eq!(late_replace.text_of_element("x0"), "NEW contract");

        let mut changed_source = text_deck("deck-A", "EU contract");
        changed_source.open_find("EU", "NEW", false, true);
        let late = changed_source.match_at(0);
        changed_source.set_thumb_text("x0", "EU revised");
        changed_source.replace_match(&late);
        assert_eq!(changed_source.text_of_element("x0"), "EU revised");

        let mut case_change = text_deck("deck-A", "EU eu");
        case_change.open_find("eu", "NEW", false, true);
        assert_eq!(case_change.matches_len(), 2);
        let late = case_change.match_at(0);
        case_change.change_case(true);
        assert_eq!(case_change.matches_len(), 0);
        case_change.replace_match(&late);
        assert_eq!(case_change.text_of_element("x0"), "EU eu");
        case_change.click_find();
        assert_eq!(case_change.matches_len(), 1);
        case_change.replace_one(0);
        assert_eq!(case_change.text_of_element("x0"), "EU NEW");

        let mut empty = text_deck("deck-A", "EU contract");
        empty.open_find("EU", "NEW", false, true);
        empty.set_find_without_dispatch("");
        empty.set_replace("X");
        empty.replace_all();
        assert_eq!(empty.text_of_element("x0"), "EU contract");
        assert!(empty.status().contains("Type text to find"));
    }

    #[test]
    fn literal_empty_replacement_repeated_hits_and_unicode_boundaries() {
        let mut empty = text_deck("deck-A", "EU contract");
        empty.open_find("EU", "OLD", false, true);
        empty.set_replace("");
        empty.replace_one(0);
        assert_eq!(empty.text_of_element("x0"), " contract");

        let mut literal = text_deck("deck-A", "EU cost");
        literal.open_find("EU", "", false, true);
        literal.set_replace("$1");
        literal.replace_all();
        assert_eq!(literal.text_of_element("x0"), "$1 cost");

        let mut repeated = text_deck("deck-A", "EU EU EU");
        repeated.open_find("EU", "", false, true);
        repeated.set_replace("NEW");
        repeated.replace_all();
        assert_eq!(repeated.text_of_element("x0"), "NEW NEW NEW");
        assert!(repeated.status().contains('3'));

        let mut combining = text_deck("deck-A", "EU\u{0301} EU");
        combining.open_find("EU", "NEW", false, true);
        assert_eq!(combining.matches_len(), 1, "EU followed by a combining mark is one word");
        combining.replace_all();
        assert_eq!(combining.text_of_element("x0"), "EU\u{0301} NEW");
    }

    #[test]
    fn notes_table_copies_undo_and_reopen_share_spans() {
        let mut table_notes = FindModel::new("deck-A");
        table_notes.add_text_element("x0", "EU body");
        table_notes.add_table_element("tab0", &["EU"]);
        table_notes.save_notes(0, &[("n1", "EU note")]);
        table_notes.open_find("EU", "", false, true);
        table_notes.set_replace("NEW");
        table_notes.replace_all();
        assert_eq!(table_notes.text_of_element("x0"), "NEW body");
        assert_eq!(table_notes.table_text("tab0", 0), "NEW");
        assert_eq!(table_notes.note_text(0, "n1"), "NEW note");

        let mut copies = text_deck("deck-A", "EU contract");
        copies.add_canvas_copy("x0");
        copies.open_find("EU", "", false, true);
        assert_eq!(copies.matches_len(), 1, "one row for the logical field");
        copies.set_replace("NEW");
        copies.replace_all();
        assert_eq!(copies.text_of_element("x0"), "NEW contract");
        assert_eq!(copies.canvas_text_of("x0"), "NEW contract");

        let mut undo_all = text_deck("deck-A", "EU EU");
        undo_all.open_find("EU", "", false, true);
        undo_all.set_replace("NEW");
        undo_all.replace_all();
        assert_eq!(undo_all.text_of_element("x0"), "NEW NEW");
        undo_all.undo();
        assert_eq!(undo_all.text_of_element("x0"), "EU EU");
        undo_all.redo();
        assert_eq!(undo_all.text_of_element("x0"), "NEW NEW");

        let mut undo_one = text_deck("deck-A", "EU EU");
        undo_one.open_find("EU", "NEW", false, true);
        undo_one.replace_one(0);
        assert_eq!(undo_one.text_of_element("x0"), "NEW EU");
        undo_one.undo();
        assert_eq!(undo_one.text_of_element("x0"), "EU EU");
        undo_one.redo();
        assert_eq!(undo_one.text_of_element("x0"), "NEW EU");

        let mut reopened = text_deck("deck-A", "body");
        reopened.save_notes(0, &[("n1", "EU one"), ("n2", "EU two")]);
        reopened.open_find("EU", "NEW", false, true);
        assert_eq!(reopened.matches_len(), 2);
        reopened.replace_all();
        assert_eq!(reopened.note_text(0, "n1"), "NEW one");
        assert_eq!(reopened.note_text(0, "n2"), "NEW two");
        reopened.open_find("NEW", "", false, true);
        assert_eq!(reopened.matches_len(), 2);
    }

    #[test]
    fn removed_slide_and_other_deck_previews_cannot_write() {
        let mut removed = text_deck("deck-A", "EU contract");
        removed.open_find("EU", "NEW", false, true);
        let late = removed.match_at(0);
        removed.remove_rail();
        removed.replace_match(&late);
        assert_eq!(removed.text_of_element("x0"), "EU contract");
        assert!(removed.status().contains("No matches to replace"));

        let mut other_deck = text_deck("deck-A", "EU contract");
        other_deck.open_find("EU", "NEW", false, true);
        let late = other_deck.match_at(0);
        other_deck.set_deck_id("deck-B");
        other_deck.set_replace("LATER");
        other_deck.replace_match(&late);
        assert_eq!(other_deck.text_of_element("x0"), "EU contract");
        other_deck.click_find();
        other_deck.replace_one(0);
        assert_eq!(other_deck.text_of_element("x0"), "LATER contract");
    }

    #[test]
    fn replace_source_keeps_one_span_engine() {
        let source = read_repo("botui/ui/suite/slides/modules/22_find_replace.js");
        assert!(source.contains("function applyPreview"));
        assert!(!source.contains("new RegExp"));
        assert!(source.contains("readInputs()"));
    }
}
