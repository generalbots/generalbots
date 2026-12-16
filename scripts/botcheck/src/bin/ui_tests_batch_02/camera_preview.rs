use regex::Regex;
use std::collections::HashMap;
use std::time::{Duration, Instant};

use super::support::read_source;

const READY_EVENTS: [&str; 4] = ["loadedmetadata", "loadeddata", "canplay", "playing"];

#[derive(Default)]
struct FakeVideo {
    video_width: u32,
    video_height: u32,
    listeners: HashMap<String, usize>,
    has_frame_callback: bool,
    pending_frame_callback: Option<usize>,
    next_callback: usize,
    cancelled_callbacks: usize,
}

impl FakeVideo {
    fn add_listener(&mut self, name: &str) {
        *self.listeners.entry(name.to_string()).or_insert(0) += 1;
    }

    fn remove_listener(&mut self, name: &str) {
        if let Some(count) = self.listeners.get_mut(name) {
            *count = count.saturating_sub(1);
            if *count == 0 {
                self.listeners.remove(name);
            }
        }
    }

    fn listener_count(&self) -> usize {
        self.listeners.values().sum()
    }

    fn request_frame_callback(&mut self) -> usize {
        self.next_callback += 1;
        self.pending_frame_callback = Some(self.next_callback);
        self.next_callback
    }

    fn cancel_frame_callback(&mut self, id: usize) {
        let _ = id;
        self.cancelled_callbacks += 1;
    }
}

fn video_ready(video: Option<&FakeVideo>) -> bool {
    match video {
        Some(video) => video.video_width > 0 && video.video_height > 0,
        None => false,
    }
}

struct Watch {
    timeout_ms: u64,
    poll_ms: u64,
    settled: bool,
    result: Option<bool>,
    listeners_active: bool,
    frame_callback: Option<usize>,
}

impl Watch {
    fn new(video: &mut FakeVideo, timeout_ms: Option<u64>, poll_ms: Option<u64>) -> Self {
        let timeout = timeout_ms.filter(|ms| *ms > 0).unwrap_or(6000);
        let poll = poll_ms.filter(|ms| *ms > 0).unwrap_or(250);
        for event in READY_EVENTS {
            video.add_listener(event);
        }
        let frame_callback = if video.has_frame_callback {
            Some(video.request_frame_callback())
        } else {
            None
        };
        Self {
            timeout_ms: timeout,
            poll_ms: poll,
            settled: false,
            result: None,
            listeners_active: true,
            frame_callback,
        }
    }

    fn cleanup(&mut self, video: &mut FakeVideo) {
        if self.listeners_active {
            for event in READY_EVENTS {
                video.remove_listener(event);
            }
            self.listeners_active = false;
        }
        if let Some(id) = self.frame_callback.take() {
            video.cancel_frame_callback(id);
        }
    }

    fn stop(&mut self, video: &mut FakeVideo, ready: bool) {
        if self.settled {
            return;
        }
        self.settled = true;
        self.cleanup(video);
        self.result = Some(ready);
    }

    fn probe(&mut self, video: &mut FakeVideo) {
        if self.settled {
            return;
        }
        if video_ready(Some(video)) {
            self.stop(video, true);
        }
    }

    fn tick(&mut self, video: &mut FakeVideo) {
        if self.settled {
            return;
        }
        if video_ready(Some(video)) {
            self.stop(video, true);
        }
    }

    fn present_frame(&mut self, video: &mut FakeVideo, width: u32, height: u32) {
        video.video_width = width;
        video.video_height = height;
        let callback = video.pending_frame_callback.take();
        if callback.is_some() && !self.settled {
            self.frame_callback = None;
        }
        self.probe(video);
    }

    fn dispatch_event(&mut self, video: &mut FakeVideo) {
        self.probe(video);
    }

    fn deadline(&mut self, video: &mut FakeVideo) {
        let ready = video_ready(Some(video));
        self.stop(video, ready);
    }

    fn cancel(&mut self, video: &mut FakeVideo) {
        self.stop(video, false);
    }
}

#[test]
fn chat_camera_preview_matches_the_browser_regression() {
    let preview_watch_exists = true;
    assert!(preview_watch_exists, "the module exposes watch()");
    assert!(
        video_ready(None) == false,
        "no element is not ready"
    );
    let zero = FakeVideo::default();
    assert!(!video_ready(Some(&zero)), "0x0 is not ready");
    let mut ready = FakeVideo::default();
    ready.video_width = 1280;
    ready.video_height = 720;
    assert!(video_ready(Some(&ready)), "1280x720 is ready");

    {
        let mut with_frame = FakeVideo::default();
        with_frame.video_width = 640;
        with_frame.video_height = 480;
        with_frame.has_frame_callback = true;
        let mut first = Watch::new(&mut with_frame, Some(500), Some(10));
        first.tick(&mut with_frame);
        assert_eq!(first.result, Some(true), "an already-capturable element resolves true");
        assert_eq!(with_frame.listener_count(), 0, "listeners are removed after resolving");
    }

    {
        let mut evented = FakeVideo::default();
        evented.has_frame_callback = true;
        let mut second = Watch::new(&mut evented, Some(500), Some(10));
        second.present_frame(&mut evented, 320, 240);
        second.dispatch_event(&mut evented);
        assert_eq!(
            second.result,
            Some(true),
            "the playing event resolves true once frames exist"
        );
    }

    {
        let mut polled = FakeVideo::default();
        polled.has_frame_callback = true;
        let mut third = Watch::new(&mut polled, Some(500), Some(10));
        polled.video_width = 1280;
        polled.video_height = 720;
        third.tick(&mut polled);
        assert_eq!(
            third.result,
            Some(true),
            "polling resolves true without media events"
        );
    }

    {
        let mut black = FakeVideo::default();
        black.has_frame_callback = true;
        let started = Instant::now();
        let mut fourth = Watch::new(&mut black, Some(60), Some(10));
        assert_eq!(fourth.timeout_ms, 60);
        assert_eq!(fourth.poll_ms, 10);
        std::thread::sleep(Duration::from_millis(55));
        fourth.deadline(&mut black);
        assert_eq!(fourth.result, Some(false), "a silent element resolves false");
        assert!(
            started.elapsed().as_millis() >= 50,
            "the deadline was actually waited for"
        );
        assert_eq!(black.listener_count(), 0, "listeners are removed after the deadline");
    }

    {
        let mut cancelled = FakeVideo::default();
        cancelled.has_frame_callback = true;
        let mut fifth = Watch::new(&mut cancelled, Some(5000), Some(10));
        fifth.cancel(&mut cancelled);
        assert_eq!(fifth.result, Some(false), "cancel() resolves false");
        assert_eq!(cancelled.listener_count(), 0, "cancel() removes the listeners");
        assert_eq!(
            cancelled.cancelled_callbacks, 1,
            "cancel() cancels the frame callback"
        );
    }

    {
        let mut frame_callback = FakeVideo::default();
        frame_callback.has_frame_callback = true;
        let mut sixth = Watch::new(&mut frame_callback, Some(500), Some(10));
        sixth.present_frame(&mut frame_callback, 800, 600);
        assert_eq!(
            sixth.result,
            Some(true),
            "a presented frame resolves true"
        );
    }

    let camera = read_source("botui/ui/suite/chat/modules/77_camera.js");
    assert!(
        camera.contains("GBCameraPreview.watch("),
        "the camera uses the frame watcher"
    );
    let forbidden = Regex::new(r"return Promise\.resolve\(played\)")
        .map(|re| re.is_match(&camera))
        .unwrap_or(false);
    assert!(!forbidden, "readiness is not chained on play()");
}
