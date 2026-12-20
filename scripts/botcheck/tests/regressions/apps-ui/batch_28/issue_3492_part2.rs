use super::*;
use regex::Regex;
use super::super::util::{paths_join, read};

#[test]
fn issue_3492_preview_host_selection_and_navigation() {
    let mut env = PreviewEnv::new("conv-a", "output/a2.png");
    env.add_group(
        "conv-a",
        &["output/a1.png", "output/a2.png", "output/a3.png"],
    );
    env.add_group("conv-b", &["output/b1.png", "output/b2.png"]);
    env.load();
    assert_eq!(
        paths_join(&env.files),
        "output/a1.png|output/a2.png|output/a3.png"
    );
    assert_eq!(env.index, 1);
    assert_eq!(env.name, "a2.png");
    assert_eq!(env.position, "2 of 3");
    assert!(!env.prev_disabled);
    assert!(!env.next_disabled);
    env.resolve_all(3);
    assert!(env.has_image());

    let mut env = PreviewEnv::new("conv-a", "output/a1.png");
    env.add_group(
        "conv-a",
        &["output/a1.png", "output/a2.png", "output/a3.png"],
    );
    env.load();
    env.resolve_all(3);
    env.next();
    assert_eq!(env.path, "output/a2.png");
    assert_eq!(env.position, "2 of 3");
    assert!(!env.prev_disabled);
    assert!(!env.next_disabled);
    env.resolve_all(3);
    env.next();
    assert_eq!(env.path, "output/a3.png");
    assert!(env.next_disabled);
    assert!(!env.prev_disabled);
    let before = env.pending.len();
    env.next();
    assert_eq!(env.path, "output/a3.png");
    assert_eq!(env.pending.len(), before);
    env.resolve_all(3);
    env.previous();
    assert_eq!(env.path, "output/a2.png");
    env.resolve_all(3);
    env.active_element = ActiveElement::PreviewBody;
    assert!(env.emit_keydown("ArrowRight", true));
    assert_eq!(env.path, "output/a3.png");
    env.resolve_all(3);
    assert!(env.emit_keydown("ArrowLeft", true));
    assert_eq!(env.path, "output/a2.png");
    env.resolve_all(3);

    let mut env = PreviewEnv::new("conv-a", "output/a2.png");
    env.add_group(
        "conv-a",
        &["output/a1.png", "output/a2.png", "output/a3.png"],
    );
    env.add_group(
        "conv-b",
        &["output/b1.png", "output/b2.png", "output/b3.png"],
    );
    env.load();
    env.resolve_all(3);
    env.open(
        "conv-b",
        "output/b2.png",
        Some(vec![
            "output/b1.png".to_string(),
            "output/b2.png".to_string(),
        ]),
    );
    assert_eq!(paths_join(&env.files), "output/b1.png|output/b2.png");
    assert_eq!(env.index, 1);
    assert_eq!(env.position, "2 of 2");
    env.resolve_all(3);
    assert_eq!(env.path, "output/b2.png");
    env.next();
    assert_eq!(env.path, "output/b2.png");
    assert!(env.next_disabled);

    let mut env = PreviewEnv::new("conv-a", "output/a1.png");
    env.add_group(
        "conv-a",
        &["output/a1.png", "output/a2.png", "output/a3.png"],
    );
    env.load();
    env.resolve_all(3);
    env.pending.clear();
    env.next();
    assert_eq!(env.pending.len(), 1);
    env.previous();
    assert_eq!(env.pending.len(), 2);
    assert_eq!(env.path, "output/a1.png");
    env.resolve_index(1, 3);
    assert!(env.has_image());
    env.resolve_index(0, 9);
    assert_eq!(env.path, "output/a1.png");
    assert_eq!(env.name, "a1.png");
    assert_eq!(env.image_count(), 1);
    assert_eq!(env.pending.len(), 0);
}

#[test]
fn issue_3492_preview_unsupported_focus_and_single_file() {
    let mut env = PreviewEnv::new("conv-a", "output/report.zip");
    env.load();
    env.resolve_all(3);
    assert_eq!(mime_of("output/report.zip"), "application/zip");
    let card = env.file_card();
    assert!(card.is_some());
    if let Some((role, note, labels)) = card {
        assert_eq!(role, "status");
        let note_re = Regex::new("Preview is not available for this type");
        assert!(note_re.map(|re| re.is_match(&note)).unwrap_or(false));
        assert!(labels.iter().any(|item| item == "Download"));
        assert!(labels.iter().any(|item| item == "Open in app"));
    }
    assert_eq!(env.name, "report.zip");

    let mut env = PreviewEnv::new("conv-a", "output/a1.png");
    env.add_group("conv-a", &["output/a1.png", "output/a2.png"]);
    env.add_group("conv-b", &["output/b1.png"]);
    env.load();
    env.resolve_all(3);
    env.next();
    env.resolve_all(3);
    assert_eq!(env.path, "output/a2.png");
    assert_eq!(env.active_element, ActiveElement::Preview);
    env.active_element = ActiveElement::PreviewBody;
    assert!(env.emit_keydown("Escape", false));
    assert!(env.wm_closed.iter().any(|id| id == "preview"));
    assert_eq!(env.wm_active, "chat");
    assert!(env
        .host
        .attachment_card("output/a2.png", "conv-a")
        .is_some());
    assert_eq!(
        env.active_element,
        ActiveElement::AttachmentName {
            path: "output/a2.png".to_string(),
            conversation: "conv-a".to_string(),
        }
    );

    let mut env = PreviewEnv::new("conv-a", "output/only.txt");
    env.load();
    assert_eq!(paths_join(&env.files), "output/only.txt");
    assert_eq!(env.position, "1 file");
    assert!(env.prev_disabled);
    assert!(env.next_disabled);
    env.resolve_all(3);

    let source = read("botserver/src/apps/commands/app_deep_links_extra.rs");
    assert!(source.contains("key: \"files\""));
    assert!(source.contains("key: \"siblings\""));
}
