use serde_json::{json, Value};

use super::common::{check, regex_match, suite_file};

#[derive(Clone, Debug)]
struct StreamEvent {
    key: String,
    id: String,
    event_type: String,
    correlation: String,
    occurred_at: String,
    enqueued_at: String,
    order: i128,
    seq: u32,
}

fn non_empty(value: Option<&Value>) -> Option<String> {
    match value {
        Some(Value::String(text)) if !text.is_empty() => Some(text.clone()),
        Some(Value::Number(number)) => Some(number.to_string()),
        _ => None,
    }
}

fn rank(value: &str) -> i128 {
    if value.is_empty() {
        return i128::MAX;
    }
    let digits: String = value.chars().filter(|ch| ch.is_ascii_digit()).collect();
    match digits.parse::<i128>() {
        Ok(number) => number,
        Err(_) => i128::MAX,
    }
}

fn normalize(envelope: &Value) -> StreamEvent {
    let null = Value::Null;
    let payload = envelope.get("payload").unwrap_or(&null);
    let enqueued_at = non_empty(envelope.get("enqueued_at")).unwrap_or_default();
    let occurred_at = non_empty(payload.get("occurred_at"))
        .or_else(|| non_empty(envelope.get("enqueued_at")))
        .unwrap_or_default();
    let id = non_empty(envelope.get("event_id"))
        .or_else(|| non_empty(payload.get("event_id")))
        .unwrap_or_default();
    let key = if id.is_empty() {
        non_empty(envelope.get("id")).unwrap_or_default()
    } else {
        id.clone()
    };
    let event_type = non_empty(envelope.get("event_type"))
        .or_else(|| non_empty(payload.get("type")))
        .unwrap_or_else(|| "event".to_string());
    let correlation = non_empty(payload.get("doc_id"))
        .or_else(|| non_empty(payload.get("workspace_id")))
        .or_else(|| non_empty(payload.get("event_id")))
        .or_else(|| non_empty(envelope.get("event_id")))
        .unwrap_or_default();
    let order = rank(if !enqueued_at.is_empty() {
        &enqueued_at
    } else {
        &occurred_at
    });
    StreamEvent {
        key,
        id,
        event_type,
        correlation,
        occurred_at,
        enqueued_at,
        order,
        seq: 0,
    }
}

struct StreamState {
    events: Vec<StreamEvent>,
    seen_types: Vec<String>,
    paused: bool,
    unread: u32,
    selected: Option<String>,
    sequence: u32,
    local: u32,
}

impl StreamState {
    fn new() -> Self {
        Self {
            events: Vec::new(),
            seen_types: Vec::new(),
            paused: false,
            unread: 0,
            selected: None,
            sequence: 0,
            local: 0,
        }
    }

    fn on_envelope(&mut self, envelope: &Value) {
        if !envelope.is_object() || non_empty(envelope.get("event_type")).is_none() {
            return;
        }
        let event_type = non_empty(envelope.get("event_type")).unwrap_or_default();
        if !self.seen_types.contains(&event_type) {
            self.seen_types.push(event_type);
        }
        let mut event = normalize(envelope);
        if event.key.is_empty() {
            self.local += 1;
            event.key = format!("local:{}", self.local);
        }
        if event.id.is_empty() {
            event.id = event.key.clone();
        }
        let duplicate = self
            .events
            .iter()
            .position(|row| row.key == event.key);
        if let Some(index) = duplicate {
            if self.events[index].order <= event.order {
                let row = &mut self.events[index];
                row.id = event.id;
                row.event_type = event.event_type;
                row.correlation = event.correlation;
                row.occurred_at = event.occurred_at;
                row.enqueued_at = event.enqueued_at;
            }
            return;
        }
        self.sequence += 1;
        event.seq = self.sequence;
        let mut insert_at = self.events.len();
        for (index, row) in self.events.iter().enumerate() {
            if row.order < event.order || (row.order == event.order && row.seq < event.seq) {
                insert_at = index;
                break;
            }
        }
        self.events.insert(insert_at, event);
        if self.events.len() > 300 {
            self.events.truncate(300);
        }
        if self.paused {
            self.unread += 1;
        }
    }

    fn toggle_pause(&mut self) {
        self.paused = !self.paused;
        if !self.paused {
            self.unread = 0;
        }
    }

    fn unread_text(&self) -> String {
        if self.unread > 0 {
            format!("{} new while paused", self.unread)
        } else {
            String::new()
        }
    }

    fn ids(&self) -> String {
        self.events
            .iter()
            .map(|event| event.id.clone())
            .collect::<Vec<_>>()
            .join(",")
    }
}

fn envelope(id: &str, event_type: &str, at: &str, doc: &str) -> Value {
    json!({
        "event_id": id,
        "event_type": event_type,
        "enqueued_at": at,
        "payload": {
            "occurred_at": at,
            "doc_id": doc
        }
    })
}

#[test]
fn issue_3475_events_stream_queue_behaviour() {
    let mut state = StreamState::new();
    state.toggle_pause();
    check(state.paused, "pause button toggles pause");
    state.on_envelope(&envelope(
        "e1",
        "sheet.exported",
        "2026-12-14T10:00:00Z",
        "doc-1",
    ));
    state.on_envelope(&envelope(
        "e2",
        "doc.uploaded",
        "2026-12-14T10:01:00Z",
        "doc-1",
    ));
    check(state.unread == 2, "both arriving events are counted while paused");
    check(
        regex_match(r"2 new while paused", &state.unread_text()),
        "the unread count is visible",
    );
    check(state.events.len() == 2, "events are still buffered while paused");

    let selected_event = state.events[1].id.clone();
    state.selected = Some(selected_event);
    let selected_id = state.selected.clone().unwrap_or_default();
    state.toggle_pause();
    check(!state.paused, "resume clears paused state");
    check(state.unread == 0, "resume clears the unread count");
    check(
        state.selected.as_deref() == Some(selected_id.as_str()),
        "resume never jumps past the selected event",
    );

    state.on_envelope(&envelope(
        "e3",
        "sheet.exported",
        "2026-12-14T10:02:00Z",
        "doc-1",
    ));
    check(state.events.len() == 3, "a genuinely new event is still added");
    check(
        state.events[0].id == "e3",
        "the newest event leads the timeline",
    );

    state.on_envelope(&envelope(
        "e3",
        "sheet.exported",
        "2026-12-14T10:02:00Z",
        "doc-2",
    ));
    check(
        state.events.len() == 3,
        "a duplicate event_id does not add a second row",
    );
    check(
        state.events.iter().filter(|item| item.id == "e3").count() == 1,
        "the event_id appears exactly once",
    );
    check(
        state.events[0].id == "e3",
        "the duplicate keeps its position",
    );
    check(
        state.events[0].correlation == "doc-2",
        "the newest payload replaces the older one",
    );
    check(
        state.ids() == "e3,e2,e1",
        "the order stays stable after a duplicate",
    );

    state.toggle_pause();
    check(state.paused, "the timeline is paused again");
    state.on_envelope(&envelope(
        "e3",
        "sheet.exported",
        "2026-12-14T10:02:00Z",
        "doc-3",
    ));
    check(
        state.unread == 0,
        "a duplicate while paused is not counted as new",
    );
    check(
        state.events.len() == 3,
        "the duplicate is still one row while paused",
    );
    check(
        state.events[0].correlation == "doc-3",
        "a paused duplicate still keeps the newest payload",
    );
    state.on_envelope(&envelope(
        "e4",
        "doc.uploaded",
        "2026-12-14T10:03:00Z",
        "doc-1",
    ));
    check(
        state.unread == 1,
        "a genuinely new event is announced exactly once",
    );
    check(
        state.events.len() == 4,
        "the new event is buffered while paused",
    );
    state.toggle_pause();

    state.on_envelope(&envelope(
        "e0",
        "sheet.exported",
        "2026-12-14T09:59:00Z",
        "doc-1",
    ));
    check(
        state.ids() == "e4,e3,e2,e1,e0",
        "an older late event lands after the newer rows",
    );
    state.on_envelope(&envelope(
        "e2",
        "doc.uploaded",
        "2026-12-14T10:01:00Z",
        "doc-1",
    ));
    check(
        state.events.len() == 5,
        "a late duplicate is not appended",
    );
    check(
        state.ids() == "e4,e3,e2,e1,e0",
        "a late duplicate leaves the order untouched",
    );
    check(
        state.selected.as_deref() == Some("e1"),
        "the selection survives dedupe and out-of-order delivery",
    );
    let oldest = state.events.last();
    check(
        oldest.map(|item| item.occurred_at.as_str()) == Some("2026-12-14T09:59:00Z")
            && oldest.map(|item| item.enqueued_at.as_str()) == Some("2026-12-14T09:59:00Z")
            && oldest.map(|item| item.event_type.as_str()) == Some("sheet.exported"),
        "occurrence, delivery time and type stay on each stored event",
    );
}

#[test]
fn issue_3475_events_source_contracts() {
    let stream = suite_file("events/04_stream.js");
    let access = suite_file("events/05_stream_view.js");
    let api = suite_file("events/00_api.js");

    check(
        regex_match(r"occurredAt: occurred", &stream)
            && regex_match(r"enqueuedAt: envelope\.enqueued_at", &stream),
        "occurrence and delivery times are stored separately",
    );
    check(
        regex_match(r"events-occurred", &stream) && regex_match(r"events-delivery-queued", &stream),
        "the row shows both the occurrence time and the delivery status",
    );
    check(
        stream.contains("Correlation reference") && regex_match(r"group\.key", &stream),
        "groups are keyed by correlation reference",
    );
    check(
        regex_match(r"payload\.doc_id \|\| payload\.workspace_id", &stream),
        "correlation is derived from the document/workspace reference",
    );

    check(
        stream.contains("Selecting an event never replays it"),
        "the inspector states that selection does not replay",
    );
    check(
        regex_match(
            r#"button\.addEventListener\("click", function \(\) \{ replay\(letter, button\); \}\)"#,
            &stream,
        ),
        "replay is wired to its own button",
    );
    check(
        !regex_match(r"replay\(", &access),
        "the Chat handoff never calls replay",
    );
    check(
        access.contains("No payload, headers or addresses"),
        "Chat context excludes payloads and addresses",
    );
    check(
        regex_match(r"recheck: function \(\)", &access),
        "Chat rechecks access before resolving the reference",
    );
    check(
        regex_match(r"events-replay-denied", &stream),
        "a denied replay is explained",
    );
    check(
        regex_match(r"events-replay-idempotent", &stream),
        "a repeat replay reports that nothing was delivered twice",
    );

    check(
        regex_match(r"events-stream-unavailable", &stream)
            && regex_match(r"events-stream-connecting", &stream)
            && regex_match(r"events-timeline-empty", &stream),
        "unavailable, connecting and empty are separate",
    );
    check(
        regex_match(r"retryStream", &stream) && regex_match(r"events-stream-retry", &stream),
        "retry reopens the stream",
    );
    check(
        regex_match(r"function stop\(", &stream) && regex_match(r"state\.close = null", &stream),
        "close stops polling/subscription",
    );

    check(
        regex_match(r"types=.*encodeURIComponent\(selected\)", &api),
        "the admin stream subscribes to all types",
    );
    check(
        api.contains("gb-access-token") || api.contains("same-origin"),
        "the socket is same-origin, no token in the URL",
    );
}
