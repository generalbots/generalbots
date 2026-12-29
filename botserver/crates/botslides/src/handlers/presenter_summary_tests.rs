use super::summarize_presentation;
use crate::types::{
    Animation, Presentation, SlideElement, TransitionConfig, TransitionSound,
};
use crate::utils::{create_blank_slide, create_default_theme};

#[test]
fn presenter_summary_discloses_model_transitions_media_and_animations() {
    let theme = create_default_theme();
    let mut deck = create_blank_slide(&theme);
    deck.id = "animated".to_string();
    deck.transition_config = Some(TransitionConfig {
        transition_type: "morph".to_string(),
        duration: 0.5,
        direction: None,
        easing: None,
        advance_on_click: true,
        advance_after_time: None,
        sound: Some(TransitionSound {
            src: "sound.wav".to_string(),
            name: "chime".to_string(),
            loop_until_next: false,
        }),
    });
    let video = SlideElement {
        id: "vid-1".to_string(),
        element_type: "video".to_string(),
        x: 0.0,
        y: 0.0,
        width: 320.0,
        height: 180.0,
        rotation: 0.0,
        content: Default::default(),
        style: Default::default(),
        animations: vec![Animation {
            animation_type: "fade".to_string(),
            trigger: "on_click".to_string(),
            duration: 0.4,
            delay: 0.0,
            direction: None,
        }],
        z_index: 0,
        locked: false,
    };
    let mut static_slide = create_blank_slide(&theme);
    static_slide.id = "static".to_string();
    static_slide.elements.push(video);
    let presentation = Presentation {
        id: "deck-4202".to_string(),
        name: "Summary".to_string(),
        owner_id: "owner".to_string(),
        slides: vec![static_slide, deck],
        theme,
        created_at: chrono::Utc::now(),
        updated_at: chrono::Utc::now(),
        slide_size: None,
        source_bucket: None,
        source_path: None,
        classification: None,
        sections: Vec::new(),
    };
    let summary = summarize_presentation("deck-4202", &presentation, None);
    assert_eq!(summary.slides, 2);
    assert_eq!(summary.transitions.len(), 1);
    assert_eq!(summary.transitions[0].slide, 1);
    assert!(summary.transitions[0]
        .reasons
        .iter()
        .any(|reason| reason == "morph"));
    assert!(summary.transitions[0]
        .reasons
        .iter()
        .any(|reason| reason == "sound"));
    assert_eq!(summary.media.len(), 1);
    assert_eq!(summary.animations.len(), 1);
    assert!(summary.static_fallback);
}

#[test]
fn presenter_summary_is_ready_for_a_static_deck() {
    let theme = create_default_theme();
    let presentation = Presentation {
        id: "static-deck".to_string(),
        name: "Static".to_string(),
        owner_id: "owner".to_string(),
        slides: vec![create_blank_slide(&theme)],
        theme,
        created_at: chrono::Utc::now(),
        updated_at: chrono::Utc::now(),
        slide_size: None,
        source_bucket: None,
        source_path: None,
        classification: None,
        sections: Vec::new(),
    };
    let summary = summarize_presentation("static-deck", &presentation, None);
    assert!(!summary.static_fallback);
    assert!(summary.transitions.is_empty());
    assert!(summary.media.is_empty());
}
