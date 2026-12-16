use super::common::{path_exists, read_rel, regex, Checks};

const LOCALES: &[&str] = &["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
const LAUNCHER_FILES: &[&str] = &[
    "botui/ui/suite/js/window-manager/01_registry.js",
    "botui/ui/suite/js/window-manager/05_start_menu.js",
    "botui/ui/suite/js/window-manager/06_deeplinks.js",
    "botui/ui/suite/js/sidebar-apps.js",
    "botui/ui/suite/js/command-palette.js",
    "botui/ui/suite/js/spotlight.js",
    "botui/ui/suite/js/pinned-launcher.js",
    "botui/ui/suite/js/widget-registry.js",
    "botui/ui/suite/js/launcher-apps-prefs.js",
    "botui/ui/suite/desktop.html",
];

fn strip_line_comments(source: &str) -> String {
    // Mirrors entries.replace(/\/\/.*$/gm, "").
    let mut out: Vec<&str> = Vec::new();
    for line in source.lines() {
        match line.find("//") {
            Some(index) => out.push(&line[..index]),
            None => out.push(line),
        }
    }
    out.join("\n")
}

fn product_apps_line(product: &str) -> Vec<String> {
    let re = match regex(r"(?m)^apps=(.*)$") {
        Ok(re) => re,
        Err(_) => return Vec::new(),
    };
    re.captures(product)
        .and_then(|caps| caps.get(1))
        .map(|value| {
            value
                .as_str()
                .split(',')
                .map(str::trim)
                .map(str::to_string)
                .collect::<Vec<_>>()
        })
        .unwrap_or_default()
}

fn check() -> Result<(), String> {
    let mut checks = Checks::new();

    let mut launcher = String::new();
    for rel in LAUNCHER_FILES {
        launcher.push_str(&read_rel(rel)?);
        launcher.push('\n');
    }
    let registry = read_rel("botui/ui/suite/js/window-manager/01_registry.js")?;
    for pattern in [r"isAdminAppId", r"canSeeAdminApps"] {
        checks.check(regex(pattern)?.is_match(&registry), pattern);
    }
    checks.check(!registry.contains("APP_ALIASES"), "no alias table");
    checks.check(!registry.contains("REMOVED_APPS"), "no removed-app map");

    let entries = format!(
        "{}{}",
        read_rel("botserver/src/apps/registry/entries.rs")?,
        read_rel("botserver/src/apps/registry/entries_extra.rs")?
    );
    checks.check(
        !path_exists("botui/ui/suite/widgets/clock.html"),
        "duplicate widget/clock.html removed (#3424)",
    );
    checks.check(
        !path_exists("botui/ui/suite/events/events-launcher.js"),
        "events self-registration launcher removed (#3436)",
    );
    checks.check(
        !read_rel("botui/ui/suite/desktop.html")?.contains("events-launcher.js"),
        "desktop does not load the events launcher (#3436)",
    );

    let clock_html = read_rel("botui/ui/suite/clock/clock.html")?;
    let clock_js = read_rel("botui/ui/suite/clock/clock.js")?;
    checks.check(
        clock_html.contains("clock.js") && clock_js.contains("widget=1"),
        "Clock app renders the widget view (#3424)",
    );
    let widget_registry = read_rel("botui/ui/suite/js/widget-registry.js")?;
    checks.check(
        widget_registry.contains("clock/clock.html?widget=1"),
        "desktop widget uses the Clock app (#3424)",
    );
    checks.check(
        widget_registry.contains("migrate("),
        "stored widget layouts migrate to clock (#3424)",
    );

    let prefs = read_rel("botui/ui/suite/js/launcher-apps-prefs.js")?;
    checks.check(
        prefs.contains("SCOPED_PREFIX") && prefs.contains("org") && prefs.contains("user"),
        "disabled-app preferences are scoped by organization and account",
    );
    checks.check(
        prefs.contains("gb:session:ready"),
        "preferences reload on session change",
    );
    checks.check(
        prefs.contains("migrateLegacy"),
        "old global preferences migrate once",
    );

    let meet_templates = read_rel("botui/ui/suite/meet/meet-templates.js")?;
    let meet_minutes = read_rel("botui/ui/suite/meet/meet-minutes.js")?;
    checks.check(
        meet_templates.contains("minutes-panel")
            && meet_minutes.contains("minutes/fragments/meeting/"),
        "Meet meeting details embed Minutes",
    );
    checks.check(
        meet_templates.contains("suite/minutes/fragments/upcoming"),
        "Meet's scheduled meetings use the real Minutes data",
    );
    let minutes_routes =
        read_rel("botserver/crates/botuifragments/src/ui_fragments/minutes_app.rs")?;
    checks.check(
        minutes_routes.contains("fragments/meeting/:id"),
        "meeting-minutes fragment route is registered",
    );

    for locale in LOCALES {
        let apps = read_rel(&format!("botlib/locales/{locale}/apps.ftl"))?;
        checks.check(
            apps.contains("app-events-name = "),
            format!("{locale}: events title key"),
        );
        checks.check(
            apps.contains("app-removed-title = "),
            format!("{locale}: removed-app title key"),
        );
        checks.check(
            apps.contains("app-admin-only-title = "),
            format!("{locale}: admin-only key"),
        );
        let meet = read_rel(&format!("botlib/locales/{locale}/meet.ftl"))?;
        checks.check(
            meet.contains("meet-minutes = ") && meet.contains("meet-minutes-empty = "),
            format!("{locale}: Meet minutes keys"),
        );
        let minutes = read_rel(&format!("botlib/locales/{locale}/suite-apps-extra.ftl"))?;
        checks.check(
            minutes.contains("minutes-meeting-heading = ")
                && minutes.contains("minutes-meeting-open = "),
            format!("{locale}: embedded Minutes keys"),
        );
    }

    checks.finish("launcher_removed_apps")
}

#[cfg(test)]
#[test]
fn launcher_removed_apps() -> Result<(), String> {
    check()
}
