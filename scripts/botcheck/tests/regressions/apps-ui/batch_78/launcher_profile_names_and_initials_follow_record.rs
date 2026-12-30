use super::launcher_profile_model::{
    from_email, humanize, initials_of, profile_model, StartMenuModel, User,
};
use super::support::{suite, Checks};

fn maria() -> User {
    User {
        display_name: "Maria Silva".to_string(),
        email: "maria.silva@example.test".to_string(),
        ..User::default()
    }
}

fn joao() -> User {
    User {
        display_name: "João Pereira".to_string(),
        email: "joao.pereira@example.test".to_string(),
        ..User::default()
    }
}

#[test]
fn launcher_profile_names_and_initials_follow_record() -> Result<(), String> {
    let mut checks = Checks::new();
    let mut app = StartMenuModel::new();
    app.set_user(Some(maria()));
    let first = app.current();
    checks.same(first.name.as_str(), "Maria Silva", "launcher names signed-in profile");
    checks.same(first.initials.as_str(), "MS", "initials come from profile record");
    checks.same(first.email.as_str(), "maria.silva@example.test", "profile keeps account email");
    checks.ok(first.resolved, "profile record resolves the label");

    app.set_user(Some(joao()));
    let second = app.current();
    checks.same(second.name.as_str(), "João Pereira", "second profile keeps its name");
    checks.same(second.initials.as_str(), "JP", "second profile keeps its initials");
    checks.ok(
        second.name != first.name && second.initials != first.initials,
        "two profiles never collapse onto one label or initial",
    );

    let email_only = User::email("ana.costa@example.test");
    app.set_user(Some(email_only.clone()));
    let from_email_profile = app.current();
    checks.same(from_email_profile.name.as_str(), "Ana Costa", "bare record falls back to email local part");
    checks.same(from_email_profile.initials.as_str(), "AC", "email fallback also yields initials");
    checks.ok(from_email_profile.name != "User", "generic label not used while email exists");
    checks.same(from_email(&email_only.email).as_str(), "Ana Costa", "email local part is humanized");

    let username_user = User::username("beatriz.alves");
    app.set_user(Some(username_user));
    checks.same(app.current().name.as_str(), "Beatriz Alves", "username is next fallback before generic");
    checks.same(app.current().initials.as_str(), "BA", "username fallback yields own initials");
    checks.same(humanize("beatriz.alves").as_str(), "Beatriz Alves", "humanize splits punctuation");

    app.set_user(None);
    let unresolved = app.current();
    checks.same(unresolved.name.as_str(), "User", "generic label reserved for unresolved identity");
    checks.ok(!unresolved.resolved, "unresolved identity is reported as such");

    app.set_user(Some(User::display_name("Élodie Müller")));
    checks.same(app.current().initials.as_str(), "ÉM", "Unicode initials stay whole");
    app.set_user(Some(User::display_name("𐐀na 𐐁mes")));
    checks.same(app.current().initials.as_str(), "𐐀𐐁", "astral initials are not split into surrogate halves");
    app.set_user(Some(User::display_name("Ana   Maria   Silva")));
    checks.same(app.current().name.as_str(), "Ana Maria Silva", "extra whitespace in record is collapsed");
    checks.same(initials_of("Ana Maria Silva").as_str(), "AS", "initials use first and last word");
    checks.ok(
        profile_model(Some(&User::display_name("Maria Silva"))).resolved,
        "resolved profile flag is true",
    );
    checks.finish("4126_profile_model")
}

#[test]
fn launcher_footer_paints_and_repaints_open_launcher() -> Result<(), String> {
    let mut checks = Checks::new();
    let mut app = StartMenuModel::new();
    app.set_user(Some(maria()));
    app.mount_footer();
    let rendered_first = app.footer_state();
    checks.same(rendered_first.name.as_str(), "Maria Silva", "footer shows profile name");
    checks.same(rendered_first.avatar.as_str(), "MS", "avatar shows profile initials");
    checks.same(rendered_first.aria.as_str(), "Maria Silva", "account group labelled with current user");
    checks.ok(
        !app.start_menu_html().contains(">U<"),
        "footer never renders shared literal U",
    );

    app.set_user(Some(joao()));
    let rendered_second = app.footer_state();
    checks.same(rendered_second.name.as_str(), "João Pereira", "switching profile repaints open launcher");
    checks.same(rendered_second.avatar.as_str(), "JP", "switching profile repaints initials");
    checks.ok(
        rendered_second.name != rendered_first.name,
        "repaint names newly active account",
    );
    checks.same(rendered_second.aria.as_str(), "João Pereira", "accessible label follows switch");

    let mut events = StartMenuModel::new();
    events.set_user(Some(maria()));
    events.mount_footer();
    events.event_user_profile(Some(joao()));
    checks.same(events.footer_state().name.as_str(), "João Pereira", "profile event repaints footer");
    events.event_session_ready();
    checks.same(events.footer_state().name.as_str(), "User", "session change drops previous account first");
    events.event_user_profile(Some(maria()));
    checks.same(events.footer_state().name.as_str(), "Maria Silva", "footer adopts refreshed identity");

    let mut snapshot_app = StartMenuModel::new();
    snapshot_app.gb_user_profile = Some(joao());
    snapshot_app.mount_footer();
    checks.same(snapshot_app.footer_state().name.as_str(), "User", "unpublished snapshot starts on generic label");
    snapshot_app.ensure();
    checks.same(snapshot_app.footer_state().name.as_str(), "João Pereira", "opening launcher adopts rail snapshot");
    checks.same(snapshot_app.footer_state().avatar.as_str(), "JP", "adopting snapshot paints initials");

    let mut builder = StartMenuModel::new();
    builder.set_user(Some(maria()));
    let html_a = builder.start_menu_html();
    builder.set_user(Some(joao()));
    let html_b = builder.start_menu_html();
    checks.ok(
        html_a.contains("Maria Silva") && html_a.contains("MS"),
        "start-menu HTML renders active profile",
    );
    checks.ok(
        html_b.contains("João Pereira") && html_b.contains("JP"),
        "rebuilt start-menu HTML renders new active profile",
    );
    checks.ok(html_a != html_b, "two profiles never produce same launcher footer");
    checks.ok(
        !html_a.contains("start-menu-avatar\">U<"),
        "hardcoded U initial is gone",
    );
    checks.finish("4126_footer_paint")
}

#[test]
fn launcher_profile_source_wiring() -> Result<(), String> {
    let mut checks = Checks::new();
    let menu = suite("js/window-manager/05_start_menu.js")?;
    checks.contains(&menu, "WM.startMenuUserFooterHTML()", "start menu delegates footer to profile module");
    checks.contains(&menu, "WM.startMenuUserEnsure()", "opening launcher revalidates identity");
    checks.rejects(&menu, r#"start-menu-avatar">U<"#, "no literal U initial remains in builder");
    let rail = suite("js/sidebar_a_core.js")?;
    checks.contains(
        &rail,
        "window.dispatchEvent(new CustomEvent(\"gb:user-profile\"",
        "rail publishes resolved profile",
    );
    checks.contains(
        &rail,
        "window.GBUserProfile = user || null;",
        "rail keeps snapshot for surfaces that render first",
    );
    checks.read_has(
        "botui/ui/suite/desktop.html",
        "/suite/js/window-manager/05a_start_menu_user.js",
        "desktop shell loads launcher profile module",
    );
    checks.read_has(
        "botui/ui/suite/js/window-manager/05a_start_menu_user.js",
        "WM.startMenuUserFooterHTML = footerHTML;",
        "profile module publishes footer delegate",
    );
    checks.finish("4126_source_wiring")
}
