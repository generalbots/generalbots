use axum::response::Redirect;

/// #3542 — the Concierge launcher is gone. Old `/concierge` and
/// `/suite/concierge` links land in Chat with its reviewed goal-planning
/// control, never on the retired planner endpoint or a blank window.
pub fn concierge_redirect_target() -> &'static str {
    "/suite/desktop.html?app=chat&plan=goal"
}

pub async fn legacy_concierge_redirect() -> Redirect {
    Redirect::permanent(concierge_redirect_target())
}

#[cfg(test)]
mod tests {
    use super::concierge_redirect_target;
    use crate::ui_server::compliance_redirect_target;

    #[test]
    fn legacy_concierge_links_land_on_chat_goal_planning() {
        assert_eq!(
            concierge_redirect_target(),
            "/suite/desktop.html?app=chat&plan=goal"
        );
    }

    #[test]
    fn legacy_compliance_links_land_on_administration_settings() {
        assert_eq!(
            compliance_redirect_target(),
            "/suite/settings/index.html?view=admin"
        );
    }
}
