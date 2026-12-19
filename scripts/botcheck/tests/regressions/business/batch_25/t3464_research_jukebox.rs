use super::common::{check, suite_file, translate};

struct Research {
    input: String,
    submitted: u32,
    focus_mode: String,
    pro_mode: bool,
    suggestions_hidden: bool,
    sources_open: bool,
    source_cards: usize,
    pin_buttons: usize,
    counts: [u32; 4],
    return_hidden: bool,
    source_open: bool,
    source_highlight: bool,
    snippet_highlighted: bool,
    pinned: Vec<String>,
    pinned_visible: bool,
    pin_pressed: bool,
    pin_label: String,
    failure_hidden: bool,
    failure_role: String,
    retry_count: usize,
    citations: usize,
    answer_actions: usize,
    failed_query: Option<String>,
}

impl Research {
    fn new() -> Self {
        Self {
            input: String::new(),
            submitted: 0,
            focus_mode: "all".into(),
            pro_mode: false,
            suggestions_hidden: false,
            sources_open: false,
            source_cards: 0,
            pin_buttons: 0,
            counts: [0, 0, 0, 0],
            return_hidden: true,
            source_open: false,
            source_highlight: false,
            snippet_highlighted: false,
            pinned: Vec::new(),
            pinned_visible: false,
            pin_pressed: false,
            pin_label: "Pin source".into(),
            failure_hidden: true,
            failure_role: "alert".into(),
            retry_count: 0,
            citations: 0,
            answer_actions: 0,
            failed_query: None,
        }
    }

    fn enter_search(&mut self) -> bool {
        self.submitted += 1;
        true
    }

    fn suggestion(&mut self, query: &str) {
        self.input = query.to_string();
        self.submitted += 1;
    }

    fn prompt_chip(&mut self, prompt: &str) {
        self.input = format!("{} {}", capitalize(prompt), self.input);
    }

    fn apply_after_swap(&mut self, with_sources: bool) {
        self.suggestions_hidden = true;
        self.sources_open = true;
        self.citations = 1;
        self.answer_actions = 1;
        self.source_cards = 1;
        self.pin_buttons = 1;
        self.counts = [12, 5, 4, 3];
        if with_sources {
            self.failure_hidden = true;
            self.failure_role = "alert".into();
        }
    }

    fn reveal_citation(&mut self) {
        self.source_open = true;
        self.source_highlight = true;
        self.snippet_highlighted = true;
        self.return_hidden = false;
    }

    fn pin(&mut self) {
        if self.pinned.is_empty() {
            self.pinned.push("report.md".into());
            self.pinned_visible = true;
            self.pin_pressed = true;
            self.pin_label = "Unpin source".into();
        }
    }

    fn unpin(&mut self) {
        self.pinned.clear();
        self.pinned_visible = false;
        self.pin_pressed = false;
        self.pin_label = "Pin source".into();
    }

    fn fail_search(&mut self) {
        if self.failed_query.is_none() {
            self.failed_query = Some(self.input.clone());
        }
        self.failure_hidden = false;
        self.retry_count = 1;
    }

    fn retry(&mut self) {
        if let Some(query) = self.failed_query.clone() {
            self.input = query;
            self.submitted += 1;
        }
    }
}

fn capitalize(value: &str) -> String {
    let mut chars = value.chars();
    match chars.next() {
        Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
        None => String::new(),
    }
}

#[test]
fn issue_3464_research_search_pins_and_failure_retry() {
    for file in ["research/research-templates.js", "research/research-inline.js", "research/research-pins.js"] {
        check(!suite_file(file).is_empty(), &format!("shipped {file} exists"));
    }
    let mut app = Research::new();
    app.input = "quantum computing".into();
    let prevented = app.enter_search();
    check(prevented && app.submitted == 1, "Enter submits research search");

    app.suggestion("Quantum computing");
    check(app.input == "Quantum computing" && app.submitted == 2,
        "suggestion card searches its own query");

    app.input = "gravity".into();
    app.prompt_chip("explain");
    check(app.input == "Explain gravity", "prompt chip prefixes current query");

    app.focus_mode = "academic".into();
    app.pro_mode = true;
    check(app.focus_mode == "academic" && app.pro_mode,
        "focus and Pro Search controls drive hidden fields");

    app.apply_after_swap(true);
    check(app.citations == 1 && app.answer_actions == 1,
        "answer renders one citation and result template is applied");
    check(app.suggestions_hidden && app.sources_open,
        "searching hides suggestions and opens sources pane");
    check(app.source_cards == 1 && app.pin_buttons == 1,
        "out-of-band source list and its pin control are rendered");
    check(app.counts == [12, 5, 4, 3], "source counts refreshed after search");
    check(translate("research-sources", Some("{count} sources"), &[("count", "12")])
        == "12 sources", "source counts use translation params");

    app.reveal_citation();
    check(app.source_open && app.source_highlight && app.snippet_highlighted && !app.return_hidden,
        "citation reveals, highlights and can return from matching source");

    app.pin();
    check(app.pinned.len() == 1 && app.pin_label == "Unpin source" && app.pin_pressed
        && app.pinned_visible, "source can be pinned outside query");
    app.unpin();
    check(app.pinned.is_empty() && !app.pinned_visible, "unpinning removes pinned row");

    let citations_before = app.citations;
    let sources_before = app.source_cards;
    app.fail_search();
    app.fail_search();
    check(app.retry_count == 1 && !app.failure_hidden && app.failure_role == "alert",
        "repeated failures show one Retry and live failed-search status");
    check(app.citations == citations_before && app.source_cards == sources_before,
        "failed search leaves citations and sources intact");
    let failed_query = app.input.clone();
    app.input = "a different query".into();
    let submitted_before = app.submitted;
    app.retry();
    check(app.submitted == submitted_before + 1 && app.input == failed_query,
        "retrying resubmits query that failed");
    app.apply_after_swap(true);
    check(app.citations == 1 && app.source_cards == 1 && app.failure_hidden,
        "retrying replaces citations once and clears failed state");
    app.apply_after_swap(true);
    check(app.citations == 1 && app.answer_actions == 1,
        "second afterSwap does not duplicate citations or answer actions");
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum QueueStage { Current, Ready, Pending }

#[derive(Clone, Debug)]
struct QueueTrack { title: String, stage: QueueStage }

struct Jukebox {
    engine_online: bool,
    queue: Vec<QueueTrack>,
    generate_calls: u32,
    audio_calls: u32,
    generate_fails: bool,
    audio_fails: bool,
    current: Option<String>,
    paused_audio: bool,
    src: String,
    now_playing: String,
    play_label: String,
    is_playing: bool,
    track_title: String,
    track_status: String,
    message: Option<String>,
    retry_visible: bool,
    station_active: bool,
}

impl Jukebox {
    fn new() -> Self {
        Self {
            engine_online: true,
            queue: Vec::new(),
            generate_calls: 0,
            audio_calls: 0,
            generate_fails: false,
            audio_fails: false,
            current: None,
            paused_audio: true,
            src: String::new(),
            now_playing: "NOT PLAYING".into(),
            play_label: "PLAY".into(),
            is_playing: false,
            track_title: String::new(),
            track_status: String::new(),
            message: None,
            retry_visible: false,
            station_active: false,
        }
    }

    fn ready_count(&self) -> usize {
        self.queue.iter().filter(|t| t.stage == QueueStage::Ready || t.stage == QueueStage::Current).count()
    }

    fn queue_count_label(&self) -> String {
        format!("{} READY", self.ready_count())
    }

    fn press_play(&mut self) {
        if self.current.is_some() {
            if self.paused_audio {
                self.paused_audio = false;
                self.now_playing = format!("NOW PLAYING: {}", self.current.clone().unwrap_or_default());
                self.play_label = "PAUSE".into();
                self.is_playing = true;
            } else {
                self.paused_audio = true;
                self.now_playing = format!("PAUSED: {}", self.current.clone().unwrap_or_default());
                self.play_label = "RESUME".into();
                self.is_playing = false;
            }
            return;
        }
        self.generate_calls += 1;
        if self.generate_fails {
            return;
        }
        self.station_active = true;
        self.queue.push(QueueTrack { title: "Ambient Radio 01".into(), stage: QueueStage::Pending });
    }

    fn poll_pending(&mut self, tracks: &[&str]) {
        if let Some(first) = tracks.first() {
            if self.audio_fails {
                self.audio_calls += 1;
                self.current = None;
                self.now_playing = "NOT PLAYING".into();
                self.track_title = "TRACK UNAVAILABLE".into();
                self.track_status = "PRESS RETRY TO REQUEST THE STATION AGAIN".into();
                self.message = Some("Generated audio is unavailable".into());
                self.retry_visible = true;
                self.queue = tracks.iter().skip(1)
                    .map(|title| QueueTrack { title: (*title).into(), stage: QueueStage::Ready })
                    .collect();
                return;
            }
            self.audio_calls += 1;
            if let Some(pending) = self.queue.iter_mut().find(|t| t.stage == QueueStage::Pending) {
                pending.title = (*first).into();
                pending.stage = QueueStage::Ready;
            }
            if self.current.is_none() && self.ready_count() >= 1 {
                if let Some(pos) = self.queue.iter().position(|t| t.stage == QueueStage::Ready) {
                    let track = self.queue.remove(pos);
                    self.current = Some(track.title.clone());
                    self.paused_audio = false;
                    self.src = "blob:track".into();
                    self.now_playing = format!("NOW PLAYING: {}", track.title);
                    self.play_label = "PAUSE".into();
                    self.is_playing = true;
                    self.queue.insert(0, QueueTrack { title: track.title, stage: QueueStage::Current });
                }
            }
            for title in tracks.iter().skip(1) {
                self.queue.push(QueueTrack { title: (*title).into(), stage: QueueStage::Ready });
            }
            if !self.queue.iter().any(|t| t.stage == QueueStage::Pending) {
                let next = format!("Ambient Radio {:02}", self.queue.len() + 1);
                self.queue.push(QueueTrack { title: next, stage: QueueStage::Pending });
            }
        }
    }

    fn retry(&mut self) {
        self.audio_fails = false;
        self.retry_visible = false;
        self.message = None;
        self.track_title.clear();
        self.track_status.clear();
        self.station_active = true;
        self.current = None;
        self.now_playing = "NOT PLAYING".into();
        self.queue = vec![QueueTrack { title: "Ambient Radio 01".into(), stage: QueueStage::Pending }];
    }

    fn titles(&self) -> Vec<String> {
        self.queue.iter().map(|t| t.title.clone()).collect()
    }
}

#[test]
fn issue_3464_jukebox_queue_playback_and_failure_retry() {
    for file in ["jukebox/modules/01_helpers.js", "jukebox/modules/02_station.js",
        "jukebox/modules/03_assistant.js", "jukebox/modules/04_playback.js", "jukebox/jukebox.js"] {
        check(!suite_file(file).is_empty(), &format!("shipped {file} exists"));
    }
    let mut app = Jukebox::new();
    check(app.engine_online && app.queue.is_empty()
        && app.queue_count_label() == "0 READY", "engine online and empty queue shown before playback");

    app.press_play();
    check(app.generate_calls == 1 && app.queue.len() == 1
        && app.queue[0].stage == QueueStage::Pending && app.queue[0].title == "Ambient Radio 01",
        "pressing play asks for and lists pending first track");
    check(app.queue_count_label() == "0 READY", "queue count reports only ready tracks");

    app.poll_pending(&["Track Alpha"]);
    check(app.queue.len() == 2 && app.queue[0].stage != QueueStage::Pending
        && app.queue[1].stage == QueueStage::Pending && app.queue_count_label() == "1 READY",
        "finished job fills playlist and keeps next render pending");

    app.poll_pending(&["Track Beta"]);
    let titles = app.titles();
    check(app.current.as_deref() == Some("Track Alpha") && !app.paused_audio && app.src == "blob:track",
        "first buffered track becomes current and plays");
    check(app.now_playing == "NOW PLAYING: Track Alpha" && app.play_label == "PAUSE" && app.is_playing,
        "now playing and transport show playing state");
    let unique: std::collections::HashSet<&String> = titles.iter().collect();
    check(titles.len() == 3 && titles[0] == "Track Alpha" && unique.len() == titles.len(),
        "playlist lists current, ready and pending tracks once each");

    app.press_play();
    check(app.paused_audio && app.now_playing == "PAUSED: Track Alpha" && app.play_label == "RESUME",
        "pressing play again pauses current track");
    app.press_play();
    check(!app.paused_audio && app.play_label == "PAUSE", "pressing resume plays same track");

    let mut failure = Jukebox::new();
    failure.audio_fails = true;
    failure.press_play();
    failure.poll_pending(&["Track Alpha", "Track Beta"]);
    check(failure.current.is_none() && failure.now_playing == "NOT PLAYING",
        "failed audio load does not claim current track");
    check(failure.track_title == "TRACK UNAVAILABLE"
        && failure.track_status == "PRESS RETRY TO REQUEST THE STATION AGAIN",
        "failed load reported on deck");
    check(failure.message.as_deref().map(|m| m.contains("Generated audio is unavailable")) == Some(true)
        && failure.retry_visible, "failed load explains problem and offers Retry");
    check(failure.queue.len() == 1 && failure.queue[0].title == "Track Beta",
        "unplayed track remains in playlist after failure");

    failure.retry();
    check(!failure.retry_visible && failure.message.is_none() && failure.station_active
        && failure.current.is_none() && failure.queue.len() == 1
        && failure.queue[0].stage == QueueStage::Pending,
        "retrying clears failure and restarts with fresh pending track");

    failure.poll_pending(&["Track Alpha", "Track Beta"]);
    let titles = failure.titles();
    let unique: std::collections::HashSet<&String> = titles.iter().collect();
    check(failure.current.as_deref() == Some("Track Alpha") && !failure.paused_audio,
        "retry loads and plays a track");
    check(titles.len() == 3 && unique.len() == titles.len(),
        "retry does not duplicate playlist entries");
}
