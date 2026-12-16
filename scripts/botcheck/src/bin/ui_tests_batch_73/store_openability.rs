use super::store_model::App;

#[derive(Clone, Debug)]
pub struct Verdict {
    pub openable: bool,
    pub blocker: String,
}

pub fn openability_verdict(app: &App) -> Verdict {
    let mut blocker = app.open_blocker.to_string();
    if blocker.is_empty() {
        if !app.enabled {
            blocker = "not_compiled".to_string();
        } else if app.url.trim().is_empty() || app.url.trim().starts_with('#') {
            blocker = "no_route".to_string();
        }
    }
    if !app.openable && blocker.is_empty() {
        blocker = "blocked".to_string();
    }
    Verdict {
        openable: blocker.is_empty() && app.openable,
        blocker,
    }
}

pub fn openability_label(app: &App, verdict: &Verdict) -> String {
    match verdict.blocker.as_str() {
        "not_compiled" => "This build does not include the app.".to_string(),
        "missing_component" => {
            "This deployment installs no component the app needs.".to_string()
        }
        "no_route" => "This app has no launch route in the current deployment.".to_string(),
        _ => format!("This app cannot run in the current deployment: {}", app.id),
    }
}

