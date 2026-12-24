    use super::*;

    fn list() -> Vec<CliModel> {
        cli_models::curated(Cli::ClaudeCode)
    }

    fn all(list: &[CliModel]) -> Vec<String> {
        list.iter().map(|m| m.id.clone()).collect()
    }

    #[test]
    fn a_listed_and_enabled_model_is_chosen_without_reading_the_list_again() {
        let models = cli_models::curated(Cli::Codex);
        assert_eq!(
            choose_listed(CODEX_CLI, DEFAULT_ID, &models, &all(&models)),
            Ok(DEFAULT_ID.to_string())
        );
        assert_eq!(
            choose_listed(CLAUDE_CODE, "opus", &list(), &all(&list())),
            Ok("opus".to_string())
        );
        assert!(choose_listed(CODEX_CLI, "not-a-model", &models, &all(&models)).is_err());
    }

    #[test]
    fn a_switched_off_model_is_refused_with_its_own_reason() {
        let enabled = vec![DEFAULT_ID.to_string()];
        let error = choose_listed(CLAUDE_CODE, "opus", &list(), &enabled)
            .expect_err("opus is off");
        assert!(error.is_switched_off(), "{error}");
        assert_eq!(error.model(), "opus");
        assert_eq!(error.label(), "Claude Code");
    }

    #[test]
    fn a_menu_value_names_the_provider_and_maybe_a_model() {
        assert_eq!(parse_choice("sub:codex-cli"), Some(("codex-cli", None)));
        assert_eq!(parse_choice(" sub:claude-code/opus "), Some(("claude-code", Some("opus"))));
        assert_eq!(parse_choice("sub:codex-cli/gpt-6.2-sol"), Some(("codex-cli", Some("gpt-6.2-sol"))));
        assert_eq!(parse_choice("sub:antigravity/"), Some(("antigravity", None)));
        assert_eq!(
            parse_choice("sub:free/nvidia/z-ai/glm-5.3-flash"),
            Some(("free", Some("nvidia/z-ai/glm-5.3-flash")))
        );
        assert_eq!(parse_choice("sub:"), None);
        assert_eq!(parse_choice("acct:x/y"), None);
    }

    #[test]
    fn only_the_cli_default_is_enabled_until_the_person_saves() {
        assert_eq!(effective_enabled(None), vec![DEFAULT_ID.to_string()]);
        assert_eq!(effective_enabled(Some(Vec::new())), Vec::<String>::new());
        let view = snapshot(CLAUDE_CODE, &list(), &effective_enabled(None));
        assert_eq!(view.models[0].id, "default");
        assert!(view.models[0].enabled && view.models[0].default);
        assert!(view.models[1..].iter().all(|r| !r.enabled && !r.default));
    }

    #[test]
    fn the_snapshot_paints_the_whole_panel_in_one_body() {
        let enabled = vec![DEFAULT_ID.to_string(), "opus".to_string()];
        let view = snapshot(CLAUDE_CODE, &list(), &enabled);
        assert_eq!(view.provider, CLAUDE_CODE);
        assert_eq!(view.label, "Claude Code");
        assert_eq!(view.default_id, DEFAULT_ID);
        assert_eq!((view.enabled_count, view.total), (2, list().len()));
        assert_eq!(view.models[0].id, DEFAULT_ID);
        assert!(view.models[0].enabled && view.models[0].default);
    }

    #[test]
    fn the_menu_lists_enabled_models_and_keeps_unknown_ids() {
        let enabled = vec!["live-only".to_string(), "sonnet".to_string()];
        let menu = menu_models(&list(), &enabled);
        assert_eq!(menu[0], json!({ "id": "sonnet", "label": "Sonnet (latest)" }));
        assert_eq!(menu[1], json!({ "id": "live-only", "label": "live-only" }));
    }

    #[test]
    fn only_cli_agents_have_a_model_list() {
        assert_eq!(cli_for("claude"), Some(Cli::ClaudeCode));
        assert_eq!(cli_for("codex"), Some(Cli::Codex));
        assert_eq!(cli_for("antigravity"), Some(Cli::Antigravity));
        assert_eq!(cli_for("chatgpt-plan"), None);
    }
