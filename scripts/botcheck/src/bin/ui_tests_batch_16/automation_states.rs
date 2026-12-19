//! Rust port of botui/ui/suite/goals/tests/3228_automation_states_test.js.

use super::common::{count_matches, read_repo_file};

fn load(relative: &str) -> String {
    match read_repo_file(relative) {
        Ok(source) => source,
        Err(error) => {
            assert!(false, "{error}");
            String::new()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn approval_failures_remain_visible_to_assistive_technology() {
        let source = load("botui/ui/suite/chat/chat-goals.js");
        let server_source =
            load("botserver/src/main_module/routes/goal_runs/automation.rs");

        assert!(source.contains("code === \"error-goals-automation-forbidden\""));
        assert!(source.contains("code === \"error-goals-automation-invalid\""));
        assert_eq!(
            count_matches(&source, "stateEl.setAttribute(\"role\", \"status\")"),
            1
        );
        assert_eq!(
            count_matches(&source, "stateEl.setAttribute(\"aria-live\", \"polite\")"),
            1
        );
        assert_eq!(
            count_matches(&source, "stateEl.setAttribute(\"aria-atomic\", \"true\")"),
            1
        );
        assert!(source.contains("setState(card, stateForResult(result))"));
        assert!(source.contains("postJson(\"/api/goals/automation/approve\", payload)"));
        assert!(source.contains(
            "setState(card, draft.key_result_id ? \"approved\" : \"saved\")"
        ));
        assert!(source.contains("result.body.run_id"));
        assert!(source.contains(
            "card.setAttribute(\"aria-disabled\", terminal ? \"true\" : \"false\")"
        ));
        assert!(source.contains("setDisabled(card, terminal)"));
        assert!(source.contains("setState(card, \"discarded\")"));
        assert!(source.contains("current.area.value = \"\""));
        assert!(source.contains("if (state === \"discarded\") current.draft = null"));
        assert!(source.contains("discarded: true"));
        assert!(source.contains("code === \"draft_not_approved\""));
        assert!(source.contains("return \"expired\""));
        assert!(source.contains("stateEl.setAttribute(\"aria-atomic\", \"true\")"));
        assert!(source.contains("discardBtn = makeButton(\"chat-autotask-draft-discard\""));
        assert!(server_source.contains("if user == scope.owner_id"));
        assert!(server_source.contains("resolve_user_role_for_bot("));
        assert!(server_source
            .contains("role.eq_ignore_ascii_case(crate::security::user_role::ROLE_ADMIN)"));
        assert!(server_source.contains("StatusCode::FORBIDDEN"));
        assert!(server_source.contains("error-goals-automation-forbidden"));
    }
}
