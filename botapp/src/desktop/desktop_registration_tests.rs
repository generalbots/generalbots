use super::*;

    #[test]
    fn exec_values_are_quoted_for_desktop_entry_rules() {
        assert_eq!(desktop_quote("/opt/General Bots/general-bots"), "\"/opt/General Bots/general-bots\"");
        assert_eq!(desktop_quote("/tmp/a$b\"c"), "\"/tmp/a\\$b\\\"c\"");
    }

    #[test]
    fn mime_types_only_include_available_formats_for_the_target_app() {
        let docs = mime_types_for("docs");
        assert!(docs.contains("application/vnd.openxmlformats-officedocument.wordprocessingml.document"));
        assert!(!docs.contains("application/pdf"), "unavailable pdf must not be advertised");
        let sheet = mime_types_for("sheet");
        assert!(sheet.contains("text/csv"));
        assert!(!sheet.contains("application/vnd.ms-excel.sheet.binary.macroEnabled.12"));
    }

    #[test]
    fn summary_describes_platform_group_and_shortcut() {
        let info = summary();
        assert_eq!(info.group_name, "General Bots");
        assert!(!info.platform.is_empty());
        assert!(!info.group_path.is_empty());
        assert!(!info.launcher_path.is_empty());
        assert!(!info.desktop_shortcut.is_empty());
        assert!(!info.manifest_path.is_empty());
    }

    #[test]
    fn app_entries_declare_the_file_argument_field_code() {
        let line = app_exec_line(std::path::Path::new("/opt/General Bots/general-bots"), "sheet");
        assert_eq!(line, "\"/opt/General Bots/general-bots\" --app sheet %f");
    }
