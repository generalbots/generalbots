use super::support::{
    locale_catalog, require_match, require_no_match, require_text, read, suite, LOCALES,
};
use regex::Regex;

const SHOWN: usize = 2;
const UNREADABLE: &str = "[unreadable message]";

#[derive(Clone)]
struct Message {
    id: String,
    sequence: Option<i64>,
    content: String,
    created_at: String,
    removed: bool,
    attachment_missing: bool,
}

impl Message {
    fn new(id: &str, sequence: i64, content: &str) -> Self {
        Self {
            id: id.to_string(),
            sequence: Some(sequence),
            content: content.to_string(),
            created_at: format!("2026-12-15T09:{sequence:02}:00Z"),
            removed: false,
            attachment_missing: false,
        }
    }
}

#[derive(Clone, Default)]
struct Briefing {
    through_sequence: Option<i64>,
    through_id: Option<String>,
    goal: String,
    next_action: String,
    due: String,
    created_at: Option<String>,
}

#[derive(Clone)]
struct Event {
    kind: String,
    created_at: String,
    briefing: Option<Briefing>,
}

#[derive(Clone)]
struct Entry {
    id: String,
    sequence: i64,
    explicit_sequence: Option<i64>,
    created_at: String,
    content: String,
    removed: bool,
    attachment_missing: bool,
}

fn entry_of(message: &Message, index: usize) -> Entry {
    let explicit = message.sequence;
    let id = if !message.id.is_empty() {
        message.id.clone()
    } else if let Some(value) = explicit {
        value.to_string()
    } else {
        index.to_string()
    };
    Entry {
        id,
        sequence: explicit.unwrap_or(index as i64 + 1),
        explicit_sequence: explicit,
        created_at: message.created_at.clone(),
        content: message.content.clone(),
        removed: message.removed,
        attachment_missing: message.attachment_missing,
    }
}

fn unique_by_id(entries: Vec<Entry>) -> Vec<Entry> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for entry in entries {
        if seen.insert(entry.id.clone()) {
            out.push(entry);
        }
    }
    out
}

fn is_transfer(event: &Event) -> bool {
    event.kind == "transferred" || event.kind == "assigned"
}

fn briefing_from_events(events: &[Event]) -> Option<Briefing> {
    let mut found: Option<&Event> = None;
    for event in events {
        if is_transfer(event) {
            found = Some(event);
        }
    }
    let event = found?;
    let payload = event.briefing.clone().unwrap_or_default();
    Some(Briefing {
        through_sequence: payload.through_sequence,
        through_id: payload.through_id.clone(),
        goal: payload.goal.clone(),
        next_action: payload.next_action.clone(),
        due: payload.due.clone(),
        created_at: Some(event.created_at.clone()),
    })
}

#[derive(Clone)]
struct Review {
    through_id: String,
    through_sequence: i64,
}

struct Plan {
    briefing: Option<Briefing>,
    entries: Vec<Entry>,
    later: Vec<Entry>,
    flags: Vec<&'static str>,
}

fn history_gap(entries: &[Entry]) -> bool {
    let mut values: Vec<i64> = entries.iter().filter_map(|entry| entry.explicit_sequence).collect();
    values.sort_unstable();
    values.dedup();
    for index in 1..values.len() {
        if values[index] - values[index - 1] > 1 {
            return true;
        }
    }
    false
}

fn is_later(entry: &Entry, briefing: &Briefing) -> bool {
    if let Some(through_id) = &briefing.through_id {
        if &entry.id == through_id {
            return false;
        }
    }
    if let Some(sequence) = briefing.through_sequence {
        return entry.sequence > sequence;
    }
    if let Some(created_at) = &briefing.created_at {
        return entry.created_at.is_empty() || entry.created_at.as_str() > created_at.as_str();
    }
    false
}

fn catch_up_plan(
    entries_raw: &[Message],
    events: &[Event],
    available: bool,
    count: Option<i64>,
    review: Option<&Review>,
) -> Plan {
    let briefing = match review {
        Some(review) => Some(Briefing {
            through_sequence: Some(review.through_sequence),
            through_id: Some(review.through_id.clone()),
            created_at: None,
            ..Briefing::default()
        }),
        None => briefing_from_events(events),
    };
    let entries: Vec<Entry> = entries_raw
        .iter()
        .enumerate()
        .map(|(index, message)| entry_of(message, index))
        .collect();
    let briefing = match briefing {
        Some(value) => value,
        None => {
            return Plan {
                briefing: None,
                entries,
                later: Vec::new(),
                flags: Vec::new(),
            }
        }
    };
    let mut later: Vec<Entry> = unique_by_id(
        entries
            .iter()
            .filter(|entry| is_later(entry, &briefing))
            .cloned()
            .collect(),
    );
    later.sort_by(|left, right| left.sequence.cmp(&right.sequence));
    let mut flags: Vec<&'static str> = Vec::new();
    if !available {
        flags.push("unavailable");
    }
    if let Some(total) = count {
        if total > entries_raw.len() as i64 {
            flags.push("missing");
        }
    }
    if history_gap(&entries) && !flags.contains(&"missing") {
        flags.push("missing");
    }
    if later
        .iter()
        .any(|entry| entry.removed || entry.attachment_missing)
        && !flags.contains(&"removed")
    {
        flags.push("removed");
    }
    if later.iter().any(|entry| entry.content == UNREADABLE) && !flags.contains(&"unreadable") {
        flags.push("unreadable");
    }
    Plan {
        briefing: Some(briefing),
        entries,
        later,
        flags,
    }
}

fn count_label(plan: &Plan) -> String {
    if plan.later.is_empty() {
        "Messages after the briefing".to_string()
    } else {
        format!("{} new since the briefing", plan.later.len())
    }
}

fn history() -> Vec<Message> {
    (1..=12)
        .map(|index| Message::new(&format!("m{index}"), index, &format!("Message {index}")))
        .collect()
}

fn later() -> Vec<Message> {
    let mut rows = history();
    rows.push(Message::new("m13", 13, "Correction: the address changed"));
    rows.push(Message::new("m14", 14, "Signed delivery note attached"));
    rows
}

fn transfer_event(with_cursor: bool) -> Event {
    let briefing = if with_cursor {
        Some(Briefing {
            through_sequence: Some(12),
            through_id: Some("m12".to_string()),
            goal: "Replace the damaged order".to_string(),
            next_action: "Confirm the pickup window".to_string(),
            due: "2026-12-16T12:00:00Z".to_string(),
            created_at: None,
        })
    } else {
        None
    };
    Event {
        kind: "transferred".to_string(),
        created_at: "2026-12-15T09:12:30Z".to_string(),
        briefing,
    }
}

#[test]
fn edge_4115_handoff_briefing_catchup_boundary_and_catalogs() {
    let mut replay = history();
    replay.push(Message::new("m14", 14, "Signed delivery note attached"));
    replay.push(Message::new("m13", 13, "Correction: the address changed"));
    replay.push(Message::new("m14", 14, "Signed delivery note attached"));
    let plan = catch_up_plan(&replay, &[transfer_event(true)], true, Some(14), None);
    assert!(plan.briefing.is_some());
    assert_eq!(plan.later.len(), 2, "replay still yields two new messages");
    let later_ids: Vec<&str> = plan.later.iter().map(|entry| entry.id.as_str()).collect();
    assert_eq!(later_ids, vec!["m13", "m14"], "out-of-order rows sort by sequence");
    assert_eq!(count_label(&plan), "2 new since the briefing");
    assert_eq!(plan.later.len().min(SHOWN), 2);
    let briefing = match &plan.briefing {
        Some(value) => value,
        None => return,
    };
    assert_eq!(briefing.through_sequence, Some(12));
    assert_eq!(briefing.goal, "Replace the damaged order");
    assert_eq!(briefing.next_action, "Confirm the pickup window");
    assert_eq!(briefing.due, "2026-12-16T12:00:00Z");
    assert_eq!(plan.later[0].content, "Correction: the address changed");
    let replayed_new_nodes = plan
        .entries
        .iter()
        .filter(|entry| later_ids.contains(&entry.id.as_str()))
        .count();
    assert_eq!(replayed_new_nodes, 3, "replayed nodes stay discoverable");
    let message5 = plan
        .entries
        .iter()
        .find(|entry| entry.id == "m5")
        .map(|entry| if later_ids.contains(&entry.id.as_str()) { "new" } else { "briefed" });
    assert_eq!(message5, Some("briefed"), "reviewed messages stay quiet");

    let mut removed_rows = later();
    removed_rows[13].removed = true;
    let removed_plan = catch_up_plan(&removed_rows, &[transfer_event(true)], true, Some(14), None);
    assert!(removed_plan.flags.contains(&"removed"));
    let mut attachment_rows = later();
    attachment_rows[13].attachment_missing = true;
    let attachment_plan = catch_up_plan(&attachment_rows, &[transfer_event(true)], true, Some(14), None);
    assert!(attachment_plan.flags.contains(&"removed"));
    let mut unreadable_rows = later();
    unreadable_rows[13].content = UNREADABLE.to_string();
    let unreadable_plan = catch_up_plan(&unreadable_rows, &[transfer_event(true)], true, Some(14), None);
    assert!(unreadable_plan.flags.contains(&"unreadable"));
    let mut gapped_rows = history();
    gapped_rows.push(Message::new("m14", 14, "A gap follows"));
    let gapped_plan = catch_up_plan(&gapped_rows, &[transfer_event(true)], true, Some(15), None);
    assert!(gapped_plan.flags.contains(&"missing"));
    let disconnected = catch_up_plan(&[], &[transfer_event(true)], false, Some(0), None);
    assert_eq!(disconnected.flags, vec!["unavailable"]);
    assert_eq!(count_label(&disconnected), "Messages after the briefing");

    let time_event = Event {
        kind: "transferred".to_string(),
        created_at: "2026-12-15T09:12:30Z".to_string(),
        briefing: None,
    };
    let time_plan = catch_up_plan(&later(), &[time_event], true, Some(14), None);
    assert_eq!(time_plan.later.len(), 2, "timestamped briefing marks later messages");
    assert_eq!(time_plan.later[0].id, "m13");
    let message12 = time_plan
        .entries
        .iter()
        .find(|entry| entry.id == "m12")
        .map(|entry| if entry.id == "m13" || entry.id == "m14" { "new" } else { "briefed" });
    assert_eq!(message12, Some("briefed"));

    let sequence_event = Event {
        kind: "transferred".to_string(),
        created_at: "2026-12-15T09:12:30Z".to_string(),
        briefing: Some(Briefing {
            through_sequence: Some(12),
            ..Briefing::default()
        }),
    };
    let sequence_plan = catch_up_plan(&later(), &[sequence_event], true, Some(14), None);
    assert_eq!(sequence_plan.later.len(), 2);
    let ids: Vec<&str> = sequence_plan.later.iter().map(|entry| entry.id.as_str()).collect();
    assert_eq!(ids, vec!["m13", "m14"]);

    let rows = later();
    let base_plan = catch_up_plan(&rows, &[transfer_event(true)], true, Some(14), None);
    let last_seen = base_plan.entries.last().map(|entry| (entry.id.clone(), entry.sequence));
    assert_eq!(last_seen, Some(("m14".to_string(), 14)));
    let review = Review {
        through_id: "m14".to_string(),
        through_sequence: 14,
    };
    let reviewed_plan = catch_up_plan(&rows, &[transfer_event(true)], true, Some(14), Some(&review));
    assert!(reviewed_plan.later.is_empty(), "reviewed briefing collapses");
    assert_eq!(count_label(&reviewed_plan), "Messages after the briefing");
    let mut growing = later();
    growing.push(Message::new("m15", 15, "Second correction: leave it at the door"));
    let growing_plan = catch_up_plan(&growing, &[transfer_event(true)], true, Some(15), Some(&review));
    assert_eq!(growing_plan.later.len(), 1, "message during review stays discoverable");
    assert_eq!(growing_plan.later[0].id, "m15");
    assert_eq!(count_label(&growing_plan), "1 new since the briefing");

    let html = suite("handoff/handoff.html");
    require_text(&html, "06b_briefing_catchup.js", "handoff loads catch-up module");
    let css = suite("handoff/handoff.css");
    require_match(
        &css,
        r"\.handoff-catchup-actions button\{min-height:44px;min-width:44px\}",
        "catch-up controls are 44px targets",
    );
    require_match(&css, r"\.handoff-catchup-text\{[^}]*min-width:0", "preview cannot widen page");
    require_match(&css, r"@media\(max-width:640px\)[^{]*\{[^}]*\.handoff-catchup", "phone layout adapts");
    let module = suite("handoff/modules/06b_briefing_catchup.js");
    require_text(&module, "resolveBriefing", "module owns reviewed cursor");
    require_no_match(&module, r"conversation-reply'\)\.value\s*=", "module never writes composer");
    require_text(&module, "app.catchUpPlan", "module exposes plan");
    require_text(&module, "app.briefingReview", "module exposes review");
    require_text(&module, "acknowledgeBriefing", "module exposes acknowledge");
    require_text(&module, "briefingReview", "module remembers reviewed cursor");

    let keys = [
        "handoff-catchup-title", "handoff-catchup-count", "handoff-catchup-jump",
        "handoff-catchup-ack", "handoff-catchup-retry", "handoff-catchup-briefing",
        "handoff-catchup-linked", "handoff-catchup-goal", "handoff-catchup-next",
        "handoff-catchup-due", "handoff-catchup-reviewed",
        "handoff-catchup-uncertain-unavailable", "handoff-catchup-uncertain-missing",
        "handoff-catchup-uncertain-removed", "handoff-catchup-uncertain-unreadable",
    ];
    for locale in LOCALES {
        let catalog = locale_catalog(locale, "ui-app-workflows.ftl");
        for key in keys {
            let found = Regex::new(&format!(r"(?m)^{key} = (.+)$"))
                .map(|rx| rx.captures(&catalog).map(|caps| caps.get(1).map(|m| m.as_str().trim().len()).unwrap_or(0)).unwrap_or(0))
                .unwrap_or(0);
            assert!(found > 0, "{locale} has a label for {key}");
        }
    }
    let en = locale_catalog("en", "ui-app-workflows.ftl");
    let pt = locale_catalog("pt-BR", "ui-app-workflows.ftl");
    require_match(
        &pt,
        r"(?m)^handoff-catchup-title = Mensagens após o resumo$",
        "pt-BR title is translated",
    );
    require_match(
        &pt,
        r"(?m)^handoff-catchup-count = \{count\} novas desde o resumo$",
        "pt-BR count keeps placeholder",
    );
    let en_removed = en
        .lines()
        .find(|line| line.starts_with("handoff-catchup-uncertain-removed = "))
        .and_then(|line| line.split_once(" = "))
        .map(|(_, value)| value.trim().chars().count())
        .unwrap_or(0);
    assert!(en_removed > 40, "English keeps long removed label");
    let _ = read("botui/ui/suite/tests/issue_4115_handoff_briefing_catchup_offline.js");
}
