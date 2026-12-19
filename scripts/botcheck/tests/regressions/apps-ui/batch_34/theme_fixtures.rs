use crate::apps_ui::batch_34::folder_root::support::require;
use crate::apps_ui::batch_34::folder_root::theme::{object, Op, ThemeRun};

fn require_visible(run: &ThemeRun, accent: &str, scheme: &str) -> Result<(), String> {
    run.visible(accent, scheme)
}

fn eq_strs(actual: &[String], expected: &[&str]) -> bool {
    actual.len() == expected.len() && actual.iter().zip(expected).all(|(a, b)| a.as_str() == *b)
}

pub fn run_fixture_checks() -> Result<(), String> {
    // success
    let mut run = ThemeRun::boot("mica");
    let old = run.active_link().ok_or_else(|| "mica boot link".to_string())?;
    let attempt = run.manager_set(object("light", "nord"));
    let staged = run.staged("nord")?;
    require(run.links() == vec![old, staged], "success stages one candidate after active")?;
    require_visible(&run, "mica", "dark")?;
    require(run.saved_json()?["accent"].as_str() == Some("mica"), "accent unchanged before load")?;
    require(run.writes() == 0 && run.changes().is_empty(), "no write/change before load")?;
    run.still()?;
    run.trigger_load(staged)?;
    require_visible(&run, "nord", "light")?;
    require(run.active_link() == Some(staged), "nord becomes active")?;
    require(run.links() == vec![staged], "old link removed")?;
    require(eq_strs(run.changes(), &["nord"]), "nord announced")?;
    require(attempt.get() == Op::True, "success promise resolves true")?;
    require(run.saved_json()?["accent"].as_str() == Some("nord"), "saved accent nord")?;
    require(run.saved_json()?["scheme"].as_str() == Some("light"), "saved scheme light")?;
    require(run.writes() == 1 && run.document_writes() == 1, "one write, one boot document write")?;
    require(run.toasts().is_empty(), "no toast on success")?;
    run.still()?;

    // failure mica and default
    for initial in ["mica", "default"] {
        let mut run = ThemeRun::boot(initial);
        let old = run.active_link();
        let attempt = run.manager_set(object("light", "aurora"));
        let rejected = run.staged("aurora")?;
        run.trigger_error(rejected)?;
        require(attempt.get() == Op::False, "failed set resolves false")?;
        require_visible(&run, initial, "dark")?;
        require(run.active_link() == old, "old link kept on failure")?;
        let expected: Vec<usize> = old.into_iter().collect();
        require(run.links() == expected, "failed candidate removed")?;
        require(run.saved_json()?["accent"].as_str() == Some(initial), "saved accent kept")?;
        require(run.state_get().accent == initial, "state get kept")?;
        require(run.writes() == 0 && run.changes().is_empty(), "failure does not write/change")?;
        require(run.toasts().len() == 1, "failure announced once")?;
        let toast = &run.toasts()[0];
        require(
            toast.title == "Theme not changed"
                && toast.body == "The theme \"Aurora\" could not be loaded. The previous theme was kept."
                && toast.kind == "error",
            "failure toast copy",
        )?;
        require(run.translations().iter().any(|key| key == "theme-load-failed-title"), "title translated")?;
        require(run.translations().iter().any(|key| key == "theme-load-failed-body"), "body translated")?;
        run.still()?;
        let retry = run.retry_toast(0)?;
        let reloaded = run.staged("aurora")?;
        run.trigger_load(reloaded)?;
        require(retry.get() == Op::True, "retry succeeds")?;
        require_visible(&run, "aurora", "light")?;
        require(run.writes() == 1 && run.toasts().len() == 1, "retry keeps single toast")?;
        require(eq_strs(run.changes(), &["aurora"]), "retry announces aurora")?;
        run.still()?;
    }

    // superseded
    let mut run = ThemeRun::boot("mica");
    let old = run.active_link().ok_or_else(|| "mica boot link".to_string())?;
    let first = run.load_theme("nord");
    let a = run.staged("nord")?;
    let second = run.load_theme("aurora");
    let b = run.staged("aurora")?;
    let latest = run.load_theme("carbon");
    let c = run.staged("carbon")?;
    require(run.links() == vec![old, c], "only newest candidate remains")?;
    run.trigger_load(a)?;
    run.trigger_error(a)?;
    run.trigger_load(b)?;
    run.trigger_error(b)?;
    require(first.get() == Op::Null && second.get() == Op::Null, "superseded promises null")?;
    require_visible(&run, "mica", "dark")?;
    require(run.writes() == 0 && run.changes().is_empty() && run.toasts().is_empty(), "superseded no side effects")?;
    run.still()?;
    run.trigger_load(c)?;
    require(latest.get() == Op::True, "latest resolves true")?;
    run.trigger_error(b)?;
    run.trigger_load(a)?;
    require_visible(&run, "carbon", "light")?;
    require(run.links() == vec![c], "carbon active")?;
    require(eq_strs(run.changes(), &["carbon"]) && run.writes() == 1 && run.toasts().is_empty(), "carbon commit")?;
    run.still()?;

    // nord wins and mica rolls back
    let mut run = ThemeRun::boot("carbon");
    let carbon = run.active_link().ok_or_else(|| "carbon boot link".to_string())?;
    let original = run.saved_json()?;
    let paper = run.manager_set(object("light", "paper"));
    let late = run.staged("paper")?;
    let nord = run.manager_set(object("dark", "nord"));
    let winner = run.staged("nord")?;
    require(run.links() == vec![carbon, winner], "nord winner staged")?;
    require_visible(&run, "carbon", "dark")?;
    require(run.saved_json()? == original && run.writes() == 0, "no write before winner loads")?;
    run.still()?;
    run.trigger_load(winner)?;
    require(nord.get() == Op::True, "nord resolves true")?;
    run.trigger_load(late)?;
    require(paper.get() == Op::Null, "paper resolves null")?;
    let committed = run.saved_json()?;
    require(
        committed == serde_json::json!({"version":1,"scheme":"dark","accent":"nord","custom":null}),
        "committed JSON includes custom null",
    )?;
    require(run.links() == vec![winner] && run.writes() == 1, "nord commit")?;
    require_visible(&run, "nord", "dark")?;
    let mica = run.manager_set(object("light", "mica"));
    let failed = run.staged("mica")?;
    require(run.links() == vec![winner, failed], "mica staged")?;
    run.trigger_error(failed)?;
    require(mica.get() == Op::False, "mica fails")?;
    require(run.saved_json()? == committed, "failed mica keeps committed")?;
    require(run.state_get().accent == "nord", "get stays nord")?;
    require(run.active_link() == Some(winner), "winner stays active")?;
    require(run.links() == vec![winner], "failed mica leaves no link")?;
    require(run.link_media(winner).as_deref() == Some("all"), "winner media all")?;
    require(run.writes() == 1 && eq_strs(run.changes(), &["nord"]), "no write/change on failed rollback")?;
    require_visible(&run, "nord", "dark")?;
    run.still()?;

    // reselect active
    let mut run = ThemeRun::boot("mica");
    let old = run.active_link().ok_or_else(|| "mica boot link".to_string())?;
    let abandoned = run.load_theme("nord");
    let staged = run.staged("nord")?;
    let reselect = run.manager_set(object("dark", "mica"));
    require(reselect.get() == Op::True && abandoned.get() == Op::Null, "reselect resolves true, abandons nord")?;
    run.trigger_load(staged)?;
    run.trigger_error(staged)?;
    require_visible(&run, "mica", "dark")?;
    require(run.links() == vec![old], "old link kept on reselect")?;
    require(run.changes().is_empty() && run.toasts().is_empty(), "no change/toast on reselect")?;
    require(run.saved_json()?["accent"].as_str() == Some("mica"), "saved accent mica")?;
    run.still()?;

    // newest fails then retry and cancel preview
    let mut run = ThemeRun::boot("mica");
    let old = run.active_link().ok_or_else(|| "mica boot link".to_string())?;
    let first = run.load_theme("nord");
    let a = run.staged("nord")?;
    let second = run.load_theme("aurora");
    let b = run.staged("aurora")?;
    let latest = run.manager_set(object("light", "carbon"));
    let c = run.staged("carbon")?;
    require(run.links() == vec![old, c], "only newest candidate staged")?;
    run.still()?;
    run.trigger_error(c)?;
    require(latest.get() == Op::False, "latest fails false")?;
    run.trigger_load(a)?;
    run.trigger_load(b)?;
    run.trigger_error(a)?;
    run.trigger_error(b)?;
    require(first.get() == Op::Null && second.get() == Op::Null, "superseded never commit")?;
    require_visible(&run, "mica", "dark")?;
    require(run.links() == vec![old], "failed candidate leaves no orphan CSS")?;
    require(run.saved_json()?["accent"].as_str() == Some("mica"), "saved still mica")?;
    require(run.writes() == 0 && run.changes().is_empty(), "no writes/changes")?;
    require(run.toasts().len() == 1, "one toast")?;
    run.still()?;
    let retry = run.retry_toast(0)?;
    let retried = run.staged("carbon")?;
    run.trigger_load(retried)?;
    require(retry.get() == Op::True, "retry carbon succeeds")?;
    require_visible(&run, "carbon", "light")?;
    require(run.links() == vec![retried], "retried active")?;
    require(eq_strs(run.changes(), &["carbon"]) && run.writes() == 1 && run.toasts().len() == 1, "retry state")?;
    run.still()?;
    let preview = run.preview_theme(object("dark", "paper"));
    let paper = run.staged("paper")?;
    require(run.links() == vec![retried, paper], "preview stages paper")?;
    let cancelled = run.cancel();
    require(cancelled.get() == Op::True, "cancel resolves true")?;
    require(preview.get() == Op::Null, "cancelled preview never commits")?;
    require(run.links() == vec![retried], "cancel leaves committed sheet")?;
    require_visible(&run, "carbon", "light")?;
    require(run.saved_json()?["accent"].as_str() == Some("carbon"), "saved carbon")?;
    require(run.saved_json()?["scheme"].as_str() == Some("light"), "saved light")?;
    require(run.writes() == 1 && eq_strs(run.changes(), &["carbon"]), "cancel never persists")?;
    run.still()?;

    Ok(())
}
