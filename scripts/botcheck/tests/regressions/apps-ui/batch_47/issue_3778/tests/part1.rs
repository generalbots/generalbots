use crate::apps_ui::batch_47::folder_impl_src::batch::common::OrAssert;
use super::*;

    #[test]
    fn file_read_failure_and_reopen_are_handled() {
        let mut model = MergeModel::open(fields());
        model.source = "Name\nAna\n".to_string();
        assert!(model.load());
        assert_eq!(model.status, "1 records loaded");
        model.upload(None);
        assert_eq!(
            model.status,
            "Could not read the file. Paste the CSV text instead."
        );
        assert_eq!(model.bar, "");
        assert_eq!(model.record_text, "");
        assert_eq!(model.result, "");
        assert_eq!(model.source, "Name\nAna\n", "typed CSV preserved for retry");

        let mut dialog = MergeModel::open(fields());
        assert_eq!(dialog.load_listeners, 1);
        assert_eq!(dialog.backdrop_count, 1);
        dialog.source = "Name\nAna\n".to_string();
        dialog.load();
        assert_eq!(dialog.status, "1 records loaded");
        let first_button = dialog.button_id;
        dialog.close();
        assert_eq!(dialog.backdrop_count, 0);
        let keydown_after_close = dialog.keydown_count;
        dialog.reopen();
        assert_ne!(dialog.button_id, first_button, "reopen builds a fresh load button");
        assert_eq!(dialog.backdrop_count, 1);
        assert_eq!(dialog.keydown_count, keydown_after_close + 1);
        assert_eq!(dialog.load_listeners, 1);
        dialog.source = "Name\nJoão\n".to_string();
        dialog.load();
        dialog.load();
        assert_eq!(dialog.load_listeners, 1, "repeated clicks never add a listener");
        assert_eq!(dialog.status, "1 records loaded");
        assert_eq!(dialog.bar, "Record 1 of 1");
        dialog.run();
        dialog.run();
        assert_eq!(dialog.result, "Name: João\nNote: ");
        assert_eq!(dialog.result.matches("Name:").count(), 1);
    }

    #[test]
    fn merge_source_and_locale_contracts() {
        let source = read_repo("botui/ui/suite/docs/modules/64_forms_dialog_merge.js");
        assert!(source.contains("upload.setAttribute(\"type\", \"file\")"));
        assert!(source.contains("upload.setAttribute(\"accept\", \".csv,text/csv,text/plain\")"));
        assert!(source.contains("var loadButton = D.button"));
        assert!(source.contains("loadButton.addEventListener(\"click\", loadSource)"));
        assert!(!source.contains("var load = D.button"));
        assert!(source.contains("function loadSource()") && source.contains("loadSource();"));
        assert!(source.contains("upload.addEventListener(\"change\""));
        assert!(source.contains("reader.readAsText(file)"));
        assert!(source.contains("M.load(source.value)"));
        assert!(source.contains("refreshRecord()"));
        assert!(source.contains("docs-forms-merge-invalid"));
        assert!(source.contains("docs-forms-merge-read-error"));
        let model_source = read_repo("botui/ui/suite/docs/modules/61_forms_merge.js");
        assert!(model_source.contains("M.parseCSV = function (text)"));
        assert!(model_source.contains("M.validateHeaders = function (headers)"));
        assert!(model_source.contains("M.run = function (records, fields, mapping)"));

        let keys = [
            "docs-forms-merge-load",
            "docs-forms-merge-count",
            "docs-forms-merge-invalid",
            "docs-forms-merge-read-error",
            "docs-forms-merge-no-data",
            "docs-forms-merge-record",
        ];
        for locale in LOCALES {
            let path = format!("botlib/locales/{locale}/docs-forms.ftl");
            let catalog = read_repo(&path);
            for key in keys {
                let pattern = format!(r"(?m)^{key} = ");
                assert!(
                    Regex::new(&pattern).or_assert("valid regex").is_match(&catalog),
                    "{locale} catalog must define {key}"
                );
            }
        }
    }
