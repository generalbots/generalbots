use super::*;

fn fixture() -> ThemeAccentSnapshot {
    let colors = |value: &str| BTreeMap::from([("accent1".to_string(), value.to_string())]);
    ThemeAccentSnapshot {
        revision: 7,
        themes: BTreeMap::from([
            ("theme1".to_string(), colors("336699")),
            ("theme2".to_string(), colors("AA5500")),
        ]),
        masters: BTreeMap::from([
            (
                "master1".to_string(),
                ThemeAccentMaster {
                    theme_id: "theme1".to_string(),
                    overrides: BTreeMap::new(),
                },
            ),
            (
                "master2".to_string(),
                ThemeAccentMaster {
                    theme_id: "theme2".to_string(),
                    overrides: BTreeMap::new(),
                },
            ),
        ]),
        layouts: BTreeMap::from([
            (
                "layout1".to_string(),
                ThemeAccentLayout {
                    master_id: "master1".to_string(),
                    overrides: BTreeMap::new(),
                },
            ),
            (
                "layout2".to_string(),
                ThemeAccentLayout {
                    master_id: "master2".to_string(),
                    overrides: BTreeMap::new(),
                },
            ),
        ]),
        slides: BTreeMap::from([
            (
                "slide1".to_string(),
                ThemeAccentSlide {
                    layout_id: "layout1".to_string(),
                    overrides: BTreeMap::new(),
                    used_tokens: None,
                },
            ),
            (
                "slide2".to_string(),
                ThemeAccentSlide {
                    layout_id: "layout1".to_string(),
                    overrides: colors("CC0000"),
                    used_tokens: None,
                },
            ),
            (
                "slide3".to_string(),
                ThemeAccentSlide {
                    layout_id: "layout2".to_string(),
                    overrides: BTreeMap::new(),
                    used_tokens: None,
                },
            ),
        ]),
    }
}
fn edit() -> ThemeAccentEdit {
    ThemeAccentEdit {
        clear_slide_override: None,
        revision: 7,
        theme_id: "theme1".to_string(),
        token: "accent1".to_string(),
        color: "228855".to_string(),
    }
}

#[test]
fn production_dispatch_retains_independent_theme_and_overrides() -> Result<(), String> {
    let snapshot = fixture();
    let preview = resolve_theme_accent(&snapshot, &edit()).map_err(|e| format!("{e:?}"))?;
    assert_eq!(preview.affected_slide_ids, ["slide1"]);
    assert_eq!(preview.values["slide1"].color, "#228855");
    assert_eq!(preview.values["slide2"].color, "#CC0000");
    assert_eq!(preview.values["slide2"].owner, "slide");
    assert_eq!(preview.values["slide3"].color, "#AA5500");
    assert!(!preview.saved);
    let json = serde_json::json!({ "snapshot": snapshot, "edit": edit() });
    assert_eq!(
        dispatch(json)?,
        serde_json::to_value(preview).map_err(|e| e.to_string())?
    );
    Ok(())
}
#[test]
fn clearing_override_and_layout_scope() -> Result<(), String> {
    let mut snapshot = fixture();
    let mut clearing = edit();
    clearing.color = "336699".to_string();
    clearing.clear_slide_override = Some("slide2".to_string());
    let cleared = resolve_theme_accent(&snapshot, &clearing).map_err(|e| format!("{e:?}"))?;
    assert_eq!(cleared.values["slide2"].color, "#336699");
    assert_eq!(cleared.values["slide2"].owner, "theme");
    assert_eq!(cleared.affected_slide_ids, ["slide2"]);
    snapshot
        .slides
        .get_mut("slide2")
        .ok_or("missing slide")?
        .overrides
        .clear();
    let preview = resolve_theme_accent(&snapshot, &edit()).map_err(|e| format!("{e:?}"))?;
    assert_eq!(preview.affected_slide_ids, ["slide1", "slide2"]);
    snapshot
        .layouts
        .get_mut("layout1")
        .ok_or("missing layout")?
        .overrides
        .insert("accent1".to_string(), "778899".to_string());
    let preview = resolve_theme_accent(&snapshot, &edit()).map_err(|e| format!("{e:?}"))?;
    assert!(preview.affected_slide_ids.is_empty());
    assert_eq!(preview.values["slide1"].owner, "layout");
    Ok(())
}
#[test]
fn missing_links_stale_invalid_and_shared_scope() {
    let mut snapshot = fixture();
    snapshot.masters.insert(
        "master_shared".to_string(),
        ThemeAccentMaster {
            theme_id: "theme1".to_string(),
            overrides: BTreeMap::new(),
        },
    );
    assert_eq!(
        resolve_theme_accent(&snapshot, &edit()).map(|p| p.shared_master_ids),
        Ok(vec!["master1".to_string(), "master_shared".to_string()])
    );
    snapshot.revision = 8;
    assert_eq!(
        resolve_theme_accent(&snapshot, &edit()),
        Err(ThemeAccentError::StaleRevision)
    );
    snapshot.revision = 7;
    snapshot.layouts.clear();
    assert_eq!(
        resolve_theme_accent(&snapshot, &edit()),
        Err(ThemeAccentError::UnresolvedThemeLink)
    );
    assert_eq!(normalized_color("red"), Err(ThemeAccentError::InvalidColor));
    assert_eq!(
        validate_token("accent1/><evil"),
        Err(ThemeAccentError::UnsupportedToken)
    );
}
