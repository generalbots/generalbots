//! People suggestions cannot issue a public recognition write.

#[test]
fn follow_is_inert_and_deliberate_praise_keeps_its_route() {
    let ui = include_str!("../../../../../botui/ui/suite/social/social.js");
    let markup = include_str!("../../../../../botui/ui/suite/social/social.html");
    let routes = include_str!("../../../../../botserver/crates/botsocial/src/handle_trending_topics.rs");
    assert!(routes.contains(r#".route("/api/social/praise", post(handle_send_praise))"#));
    assert!(!markup.contains("onclick=\"followPerson"));
    assert!(!ui.contains("/api/social/praise"));
    let start = ui.find("function followPerson()").expect("compatibility handler");
    let end = ui[start..].find("function addPostImage").expect("end of handler");
    let runtime = rquickjs::Runtime::new().expect("QuickJS runtime");
    let context = rquickjs::Context::full(&runtime).expect("QuickJS context");
    context.with(|ctx| {
        ctx.eval::<(), _>(&ui[start..start + end]).expect("load the actual handler");
        let inert = ctx.eval::<bool, _>("followPerson('synthetic') === false")
            .expect("a retained inline action must not require network or DOM access");
        assert!(inert);
    });
}

#[test]
fn people_cards_are_disabled_described_and_scoped_to_the_latest_request() {
    let ui = include_str!("../../../../../botui/ui/suite/social/social.js");
    assert!(ui.contains(r#"class="btn-follow" disabled"#));
    assert!(ui.contains(r#"aria-describedby="' + escapeAttr(noteId)"#));
    assert!(ui.contains("social-follow-unavailable"));
    assert_eq!(ui.matches("!el.isConnected || revision !== peopleRevision").count(), 2);
    for locale in ["en", "pt-BR", "es", "fr", "de", "it", "ru", "ja", "ko", "zh-CN"] {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../botlib/locales").join(locale).join("suite-social.ftl");
        let catalog = std::fs::read_to_string(path).expect("Social translations");
        assert!(catalog.contains("social-follow-unavailable = "), "{locale}");
    }
}
