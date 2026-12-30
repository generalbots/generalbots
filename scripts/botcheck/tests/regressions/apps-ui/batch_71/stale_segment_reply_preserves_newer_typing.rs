use super::support::{require_match, require_text, suite};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq)]
struct Segment {
    id: String,
    target: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Draft {
    id: String,
    segments: Vec<Segment>,
}

#[derive(Clone, Debug)]
struct SaveRequest {
    draft_id: String,
    segment_id: String,
    revision: u32,
    sequence: u32,
    load_sequence: u32,
}

#[derive(Clone, Debug)]
struct PendingEdit {
    request: SaveRequest,
    reply: Draft,
    resolved: bool,
}

#[derive(Clone, Debug)]
struct LoadRequest {
    draft_id: String,
    sequence: u32,
}

struct TranslationModel {
    draft: Option<Draft>,
    active_draft_id: String,
    load_sequence: u32,
    save_sequence: u32,
    latest_save_by_segment: BTreeMap<String, u32>,
    segment_revisions: BTreeMap<String, u32>,
    dirty_segments: BTreeMap<String, String>,
    dirty_draft_id: String,
    busy: bool,
    render_segments: usize,
    cleared: Vec<String>,
    status: Vec<(String, Option<String>)>,
    pending: Vec<PendingEdit>,
}

impl TranslationModel {
    fn boot() -> Self {
        let mut segment_revisions = BTreeMap::new();
        segment_revisions.insert("seg-1".to_string(), 1);
        let mut dirty_segments = BTreeMap::new();
        dirty_segments.insert("seg-1".to_string(), "new typing".to_string());
        Self {
            draft: Some(Draft {
                id: "draft-1".to_string(),
                segments: vec![Segment {
                    id: "seg-1".to_string(),
                    target: "old".to_string(),
                }],
            }),
            active_draft_id: "draft-1".to_string(),
            load_sequence: 1,
            save_sequence: 0,
            latest_save_by_segment: BTreeMap::new(),
            segment_revisions,
            dirty_segments,
            dirty_draft_id: "draft-1".to_string(),
            busy: false,
            render_segments: 0,
            cleared: Vec::new(),
            status: Vec::new(),
            pending: Vec::new(),
        }
    }

    fn current_draft_id(&self) -> String {
        match &self.draft {
            Some(draft) if !draft.id.is_empty() => draft.id.clone(),
            _ => String::new(),
        }
    }

    fn local_revision(&self, segment_id: &str) -> u32 {
        match self.segment_revisions.get(segment_id) {
            Some(revision) => *revision,
            None => 0,
        }
    }

    fn is_current_load(&self, request: &LoadRequest) -> bool {
        self.load_sequence == request.sequence
            && self.active_draft_id == request.draft_id
    }

    fn is_current_save(&self, request: &SaveRequest) -> bool {
        self.latest_save_by_segment.get(&request.segment_id) == Some(&request.sequence)
            && self.load_sequence == request.load_sequence
            && self.active_draft_id == request.draft_id
            && self.current_draft_id() == request.draft_id
    }

    fn set_status(&mut self, message: &str, kind: Option<&str>) {
        self.status.push((message.to_string(), kind.map(|value| value.to_string())));
    }

    fn save_segment(&mut self, segment_id: &str, target: &str) {
        let draft_id = self.current_draft_id();
        if draft_id.is_empty() {
            return;
        }
        let key = segment_id.to_string();
        self.save_sequence += 1;
        let request = SaveRequest {
            draft_id,
            segment_id: key.clone(),
            revision: self.local_revision(&key),
            sequence: self.save_sequence,
            load_sequence: self.load_sequence,
        };
        self.latest_save_by_segment
            .insert(key.clone(), request.sequence);
        self.pending.push(PendingEdit {
            request,
            reply: Draft {
                id: "draft-1".to_string(),
                segments: vec![Segment {
                    id: segment_id.to_string(),
                    target: target.to_string(),
                }],
            },
            resolved: false,
        });
    }

    fn resolve_pending_edit(&mut self) {
        let index = match self.pending.iter().position(|entry| !entry.resolved) {
            Some(position) => position,
            None => return,
        };
        self.pending[index].resolved = true;
        let request = self.pending[index].request.clone();
        let reply = self.pending[index].reply.clone();
        if !self.is_current_save(&request) {
            return;
        }
        let newer_typing = self.local_revision(&request.segment_id) != request.revision;
        if newer_typing {
            return;
        }
        self.cleared.push(request.segment_id.clone());
        self.draft = Some(reply);
        self.render_segments += 1;
        self.set_status("translation-notice-saved", Some("busy"));
    }

    fn open_draft(&mut self, id: &str) {
        self.load_sequence += 1;
        let request = LoadRequest {
            draft_id: id.to_string(),
            sequence: self.load_sequence,
        };
        self.active_draft_id = request.draft_id.clone();
        self.busy = true;
        if self.is_current_load(&request) {
            self.draft = Some(Draft {
                id: id.to_string(),
                segments: vec![Segment {
                    id: "seg-1".to_string(),
                    target: "server".to_string(),
                }],
            });
            self.render_segments += 1;
            self.set_status("", None);
        }
        if self.is_current_load(&request) {
            self.busy = false;
        }
    }
}

#[test]
fn stale_segment_reply_preserves_newer_typing() {
    let source = suite("translation/modules/05_actions.js");
    require_match(
        &source,
        r"function isCurrentSave\(request\)",
        "stale-save guard is defined",
    );
    require_text(
        &source,
        "var newerTyping = localRevision(key) !== request.revision;",
        "newer typing is detected against the request revision",
    );
    require_text(
        &source,
        "A.state.latestSaveBySegment[key] = request.sequence;",
        "latest save sequence is tracked per segment",
    );
    require_text(
        &source,
        "A.setStatus(A.t(\"translation-notice-saved\"), \"busy\");",
        "saved notice is only emitted by a current save",
    );
    require_match(
        &source,
        r"function isCurrentLoad\(request\)",
        "stale-load guard is defined",
    );

    let mut run = TranslationModel::boot();
    run.save_segment("seg-1", "old");
    assert_eq!(run.pending.len(), 1, "editSegment is in flight");

    run.segment_revisions.insert("seg-1".to_string(), 2);
    run.dirty_segments
        .insert("seg-1".to_string(), "new typing".to_string());
    run.resolve_pending_edit();

    assert_eq!(
        run.render_segments, 0,
        "the stale reply does not re-render the segments"
    );
    assert!(
        run.cleared.is_empty(),
        "the newer typing is still marked dirty"
    );
    assert_eq!(
        run.dirty_segments.get("seg-1").map(String::as_str),
        Some("new typing"),
        "the newer text survives the late save"
    );
    assert!(
        !run.status
            .iter()
            .any(|(message, _)| message == "translation-notice-saved"),
        "the late reply does not announce the segment as saved"
    );
}

#[test]
fn late_draft_reply_does_not_reopen_the_previous_draft() {
    let mut run = TranslationModel::boot();
    run.save_segment("seg-1", "old");
    assert_eq!(
        run.pending.len(),
        1,
        "editSegment is in flight on draft-1"
    );

    run.open_draft("draft-2");
    assert_eq!(
        run.draft.as_ref().map(|draft| draft.id.as_str()),
        Some("draft-2"),
        "draft-2 is the open draft"
    );
    assert_eq!(run.active_draft_id, "draft-2", "draft-2 is the active draft id");

    run.resolve_pending_edit();
    assert_eq!(
        run.draft.as_ref().map(|draft| draft.id.as_str()),
        Some("draft-2"),
        "the late draft-1 reply does not reopen draft-1"
    );
    assert!(
        !run.status
            .iter()
            .any(|(message, _)| message == "translation-notice-saved"),
        "the late draft-1 reply does not announce a save on draft-2"
    );
}
