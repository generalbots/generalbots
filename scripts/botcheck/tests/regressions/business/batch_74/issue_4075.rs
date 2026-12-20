use super::common::{require_match, require_text, suite};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MediaKind {
    Audio,
    Video,
}

#[derive(Clone, Debug)]
struct Media {
    playback_rate: f64,
}

impl Media {
    fn new() -> Self {
        Self { playback_rate: 1.0 }
    }
}

struct PlayerState {
    playback_rate: f64,
    audio: Media,
    video: Media,
    active: Option<MediaKind>,
}

impl PlayerState {
    fn new() -> Self {
        Self {
            playback_rate: 1.0,
            audio: Media::new(),
            video: Media::new(),
            active: None,
        }
    }

    fn set_speed(&mut self, value: &str) {
        let rate = match value.trim().parse::<f64>() {
            Ok(parsed) if parsed.is_finite() && parsed > 0.0 => parsed,
            _ => return,
        };
        self.playback_rate = rate;
        match self.active {
            Some(MediaKind::Audio) => self.audio.playback_rate = rate,
            Some(MediaKind::Video) => self.video.playback_rate = rate,
            None => {}
        }
    }

    fn show_audio(&mut self) {
        self.audio.playback_rate = self.playback_rate;
        self.active = Some(MediaKind::Audio);
    }

    fn show_video(&mut self) {
        self.video.playback_rate = self.playback_rate;
        self.active = Some(MediaKind::Video);
    }

    fn active_rate(&self) -> f64 {
        match self.active {
            Some(MediaKind::Audio) => self.audio.playback_rate,
            Some(MediaKind::Video) => self.video.playback_rate,
            None => self.playback_rate,
        }
    }
}

#[test]
fn player_speed_retained_and_applied_to_late_media() {
    let playback = suite("player/modules/03_playback.js");
    require_match(
        &playback,
        r"function plBindMedia\(media\)",
        "media binding applies the retained speed",
    );
    require_text(
        &playback,
        "media.playbackRate = PL.playbackRate || 1;",
        "bound media receives the stored playback rate",
    );
    require_text(
        &playback,
        "PL.playbackRate = rate;",
        "speed selection updates the stored rate",
    );
    require_text(
        &playback,
        "if (PL.player) {",
        "speed changes also update the active player",
    );
    require_text(
        &playback,
        "PL.player.playbackRate = rate;",
        "active media follows a later speed change",
    );

    let mut state = PlayerState::new();
    state.set_speed("1.5");
    assert_eq!(state.playback_rate, 1.5, "speed selection is retained in player state");

    state.show_audio();
    assert_eq!(state.audio.playback_rate, 1.5, "audio receives the retained speed");

    state.show_video();
    assert_eq!(state.video.playback_rate, 1.5, "video receives the retained speed");

    state.set_speed("1");
    assert_eq!(state.video.playback_rate, 1.0, "active media follows a later speed change");
    assert_eq!(state.active_rate(), 1.0, "the active video remains the selected media");
}
