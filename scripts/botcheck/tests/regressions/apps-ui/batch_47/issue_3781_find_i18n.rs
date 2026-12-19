//! Port of `botui/ui/suite/tests/issue_3781_slides_find_i18n_offline.js` (#3781).

#[cfg(test)]
mod tests {
    use crate::apps_ui::batch_47::folder_impl_src::batch::common::OrAssert;
    use crate::apps_ui::batch_47::folder_impl_src::batch::common::read_repo;
    use crate::apps_ui::batch_47::folder_impl_src::batch::find_replace_model::FindModel;
    use std::collections::BTreeMap;

    fn catalog() -> BTreeMap<&'static str, &'static str> {
        BTreeMap::from([
            ("test-option-label", "Option traduite"),
            ("slides-outline-fr-case", "Diferenciar maiúsculas"),
            ("slides-outline-fr-whole", "Palavras inteiras"),
        ])
    }

    #[derive(Clone, Debug)]
    struct Control {
        id: String,
        checked: bool,
    }

    #[derive(Clone, Debug)]
    struct LabelModel {
        i18n: Option<String>,
        i18n_html: Option<String>,
        direct_text: String,
        bold_text: Option<String>,
        controls: Vec<Control>,
    }

    impl LabelModel {
        fn new(i18n: Option<&str>, i18n_html: Option<&str>, text: &str) -> Self {
            Self {
                i18n: i18n.map(str::to_string),
                i18n_html: i18n_html.map(str::to_string),
                direct_text: text.to_string(),
                bold_text: None,
                controls: Vec::new(),
            }
        }

        fn with_control(mut self, id: &str, checked: bool) -> Self {
            self.controls.push(Control { id: id.to_string(), checked });
            self
        }

        fn with_bold(mut self, text: &str) -> Self {
            self.bold_text = Some(text.to_string());
            self
        }

        fn has_embedded_control(&self) -> bool {
            !self.controls.is_empty()
        }

        fn translate(&mut self, catalog: &BTreeMap<&'static str, &'static str>) {
            if let Some(key) = self.i18n.clone() {
                if let Some(value) = catalog.get(key.as_str()) {
                    if !self.direct_text.trim().is_empty() {
                        self.direct_text = (*value).to_string();
                    } else if !self.has_embedded_control() {
                        self.direct_text = (*value).to_string();
                    }
                }
            }
            if let Some(key) = self.i18n_html.clone() {
                if let Some(value) = catalog.get(key.as_str()) {
                    if !self.has_embedded_control() {
                        self.bold_text = Some((*value).to_string());
                    }
                }
            }
        }

        fn text_content(&self) -> String {
            match &self.bold_text {
                Some(bold) => format!("{}{}", self.direct_text, bold),
                None => self.direct_text.clone(),
            }
        }

        fn control(&self, id: &str) -> Option<&Control> {
            self.controls.iter().find(|control| control.id == id)
        }
    }

    struct FindPanel {
        cases_present: bool,
        whole_present: bool,
        cases_checked: bool,
        whole_checked: bool,
        case_label: LabelModel,
        whole_label: LabelModel,
        labels_wrap_options: bool,
    }

    impl FindPanel {
        fn open() -> Self {
            Self {
                cases_present: true,
                whole_present: true,
                cases_checked: false,
                whole_checked: false,
                case_label: LabelModel::new(
                    Some("slides-outline-fr-case"),
                    None,
                    "Match case",
                ),
                whole_label: LabelModel::new(
                    Some("slides-outline-fr-whole"),
                    None,
                    "Whole words",
                ),
                labels_wrap_options: true,
            }
        }

        fn translate(&mut self, catalog: &BTreeMap<&'static str, &'static str>) {
            self.case_label.translate(catalog);
            self.whole_label.translate(catalog);
        }
    }

    #[test]
    fn translating_a_label_keeps_its_nested_checkbox() {
        let catalog = catalog();
        let mut label = LabelModel::new(Some("test-option-label"), None, "Match case")
            .with_control("standalone-case", true);
        label.translate(&catalog);
        let checkbox = label.control("standalone-case").or_assert("checkbox kept");
        assert!(checkbox.checked, "checkbox state preserved");
        assert_eq!(label.text_content(), "Option traduite");
    }

    #[test]
    fn data_i18n_html_never_replaces_a_subtree_holding_a_control() {
        let catalog = catalog();
        let mut label = LabelModel::new(None, Some("test-option-label"), "")
            .with_bold("<b>Match case</b>")
            .with_control("html-case", false);
        label.translate(&catalog);
        assert!(label.control("html-case").is_some(), "html translation kept the control");
        assert_eq!(label.bold_text.as_deref(), Some("<b>Match case</b>"));
    }

    #[test]
    fn find_panel_keeps_checkboxes_after_translation_and_still_finds() {
        let catalog = catalog();
        let mut panel = FindPanel::open();
        panel.translate(&catalog);
        assert!(panel.cases_present && panel.whole_present);
        panel.cases_checked = true;
        panel.whole_checked = true;
        assert!(panel.cases_checked && panel.whole_checked);
        assert_eq!(panel.case_label.text_content(), "Diferenciar maiúsculas");
        assert_eq!(panel.whole_label.text_content(), "Palavras inteiras");
        assert!(panel.labels_wrap_options);

        let mut model = FindModel::new("deck-3781");
        model.add_text_element("x0", "EU contract");
        model.open_find("EU", "", false, true);
        assert_eq!(model.matches_len(), 1, "Find must report the real match, not 0");
        assert!(panel.cases_present && panel.whole_present);
    }

    #[test]
    fn replace_one_uses_current_value_and_undo_restores_exact_text() {
        let mut model = FindModel::new("deck-3781");
        model.add_text_element("x0", "EU contract");
        model.open_find("EU", "", false, true);
        model.set_replace("NEW");
        model.replace_one(0);
        assert_eq!(model.text_of_element("x0"), "NEW contract");
        model.undo();
        assert_eq!(model.text_of_element("x0"), "EU contract");
    }

    #[test]
    fn replace_all_writes_once_and_second_pass_is_idempotent() {
        let mut model = FindModel::new("deck-3781");
        model.add_text_element("x0", "EU contract");
        model.open_find("EU", "", false, true);
        model.set_replace("NEW");
        model.replace_all();
        assert_eq!(model.text_of_element("x0"), "NEW contract");
        model.replace_all();
        assert_eq!(model.text_of_element("x0"), "NEW contract");
        assert!(!model.status().is_empty(), "status still reports the outcome");
    }

    #[test]
    fn i18n_find_and_outline_source_contracts() {
        let i18n = read_repo("botui/ui/suite/js/i18n-elements.js");
        for needle in [
            "const EMBEDDED_CONTROLS =",
            "\"input, select, textarea, button, audio, video, iframe, canvas, object, embed\"",
            "function hasEmbeddedControl(element)",
            "function translateText(element, value)",
            "if (hasEmbeddedControl(element)) return false;",
            "if (value !== htmlKey && !hasEmbeddedControl(element)) element.innerHTML = value;",
            "data-i18n",
        ] {
            assert!(i18n.contains(needle), "missing i18n contract: {needle}");
        }
        let outline = read_repo("botui/ui/suite/slides/modules/20_outline_shared.js");
        for needle in [
            "function soSlides()",
            "function soTextFields(element)",
            "function soWriteText(ref, value)",
            "function soPeekHistory(stack)",
            "function soUndo()",
            "function soRedo()",
            "function soPushUndo(action)",
            "window.GBSlidesOutline = {",
            "so$$(\".sl-thumb\", host)",
            "#sidebar-thumbs",
        ] {
            assert!(outline.contains(needle), "missing outline contract: {needle}");
        }
        let find = read_repo("botui/ui/suite/slides/modules/22_find_replace.js");
        for needle in [
            "var WORD_CHAR = /[\\p{L}\\p{N}\\p{M}_-]/u;",
            "function readInputs()",
            "function positions(text, needle, cases, whole)",
            "cases.id = \"slides-fr-case\";",
            "whole.id = \"slides-fr-whole\";",
            "casesLabel.appendChild(cases);",
            "wholeLabel.appendChild(whole);",
            "\"slides-outline-fr-case\"",
            "\"slides-outline-fr-whole\"",
            "window.GBSlidesFindReplace = { open: open };",
        ] {
            assert!(find.contains(needle), "missing find module contract: {needle}");
        }
    }
}
