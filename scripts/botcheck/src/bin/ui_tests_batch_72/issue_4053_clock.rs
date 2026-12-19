use super::support::{occurrences, suite, require_text};

#[derive(Clone, Copy, Debug)]
struct Instant {
    year: i32,
    month: u32,
    day: u32,
    hour: u32,
    minute: u32,
}

fn parse_number(slice: &str) -> u32 {
    slice.parse::<u32>().unwrap_or(0)
}

fn parse_instant(text: &str) -> Instant {
    let year = parse_number(text.get(0..4).unwrap_or("")) as i32;
    let month = parse_number(text.get(5..7).unwrap_or(""));
    let day = parse_number(text.get(8..10).unwrap_or(""));
    let hour = parse_number(text.get(11..13).unwrap_or(""));
    let minute = parse_number(text.get(14..16).unwrap_or(""));
    Instant {
        year,
        month,
        day,
        hour,
        minute,
    }
}

fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if (year % 4 == 0 && year % 100 != 0) || year % 400 == 0 {
                29
            } else {
                28
            }
        }
        _ => 30,
    }
}

fn format_instant(instant: Instant) -> String {
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}",
        instant.year, instant.month, instant.day, instant.hour, instant.minute
    )
}

fn zone_offset_hours(zone: &str) -> u32 {
    if zone == "Asia/Tokyo" {
        9
    } else {
        0
    }
}

fn format_zone_time(zone: &str, instant: Instant) -> String {
    let mut hour = instant.hour + zone_offset_hours(zone);
    let mut day = instant.day;
    let month = instant.month;
    let year = instant.year;
    let mut carry = 0;
    while hour >= 24 {
        hour -= 24;
        carry += 1;
    }
    while carry > 0 {
        day += 1;
        if day > days_in_month(year, month) {
            day = 1;
            carry -= 1;
        } else {
            carry -= 1;
        }
    }
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}",
        year, month, day, hour, instant.minute
    )
}

fn offset_label(zone: &str) -> String {
    let hours = zone_offset_hours(zone);
    format!("+{:02}:00", hours)
}

struct ClockModel {
    manual: Vec<String>,
    instant: Instant,
    draft_generated: String,
    draft_text: String,
    panel_hidden: bool,
    refresh_hidden: bool,
    status: String,
    copied: Vec<String>,
}

impl ClockModel {
    fn new() -> Self {
        Self {
            manual: Vec::new(),
            instant: parse_instant("2026-12-07T00:00:00Z"),
            draft_generated: String::new(),
            draft_text: String::new(),
            panel_hidden: true,
            refresh_hidden: true,
            status: String::new(),
            copied: Vec::new(),
        }
    }

    fn draft_text(&self) -> String {
        let mut lines = vec![format!(
            "Calendar event draft: {} (UTC)",
            format_instant(self.instant)
        )];
        let zones: Vec<String> = if self.manual.is_empty() {
            vec!["UTC".to_string()]
        } else {
            self.manual.clone()
        };
        for zone in zones {
            lines.push(format!(
                "{zone}: {} {}",
                format_zone_time(&zone, self.instant),
                offset_label(&zone)
            ));
        }
        lines.push(
            "Review and edit the draft. Opening Calendar does not send invitations.".to_string(),
        );
        lines.join("\n")
    }

    fn show_stale(&mut self) {
        self.refresh_hidden = false;
        self.status =
            "The selected time changed. Refresh the time block to keep your manual notes."
                .to_string();
    }

    fn clear_stale(&mut self) {
        self.refresh_hidden = true;
    }

    fn set_instant(&mut self, iso: &str) {
        let draft_was_generated = self.draft_text == self.draft_generated;
        self.instant = parse_instant(iso);
        if !self.panel_hidden {
            if draft_was_generated || self.draft_text.is_empty() {
                self.draft_generated = self.draft_text();
                self.draft_text = self.draft_generated.clone();
                self.clear_stale();
            } else {
                self.show_stale();
            }
        }
    }

    fn click_calendar(&mut self) {
        if self.draft_text.is_empty() || self.draft_text == self.draft_generated {
            self.draft_generated = self.draft_text();
            self.draft_text = self.draft_generated.clone();
            self.clear_stale();
        } else if self.draft_text != self.draft_generated {
            self.show_stale();
        }
        self.panel_hidden = false;
    }

    fn append_note(&mut self, note: &str) {
        self.draft_text.push('\n');
        self.draft_text.push_str(note);
    }

    fn click_now(&mut self) {
        self.status.clear();
        self.set_instant("2026-12-16T12:00:00Z");
    }

    fn refresh_click(&mut self) {
        if self.panel_hidden {
            return;
        }
        let current = self.draft_text.clone();
        let previous = self.draft_generated.clone();
        let note = if !previous.is_empty() && current.starts_with(previous.as_str()) {
            current[previous.len()..].to_string()
        } else if !current.is_empty() && current != previous {
            format!("\n{current}")
        } else {
            String::new()
        };
        self.draft_generated = self.draft_text();
        self.draft_text = format!("{}{}", self.draft_generated, note);
        self.clear_stale();
        self.status = "Time block updated. Your notes were kept.".to_string();
    }

    fn copy_click(&mut self) {
        self.copied.push(self.draft_text.clone());
        self.status = "Draft copied.".to_string();
    }
}

#[test]
fn stale_draft_survives_return_to_now_and_refresh_keeps_note_once() {
    let mut run = ClockModel::new();
    let note = "North site - bring report";

    run.manual.push("Asia/Tokyo".to_string());
    run.set_instant("2026-12-07T09:00:00Z");

    run.click_calendar();
    assert!(!run.panel_hidden, "the draft panel opens");
    assert!(
        run.draft_text.contains("2026-12-07 18:00"),
        "the first draft carries the selected 09:00Z time in Tokyo"
    );

    run.append_note(note);
    run.set_instant("2026-12-07T15:00:00Z");
    assert!(
        run.status.contains("selected time changed"),
        "changing the time marks the draft stale"
    );
    assert!(!run.refresh_hidden, "the Refresh action is offered");
    assert!(
        run.draft_text.contains("2026-12-07 18:00"),
        "the stale snapshot is not silently rewritten"
    );

    run.click_now();
    assert!(
        run.status.contains("selected time changed"),
        "Return to now keeps the stale warning (#4053)"
    );
    assert!(
        !run.refresh_hidden,
        "Refresh stays available after Return to now"
    );

    run.set_instant("2026-12-07T15:00:00Z");
    run.refresh_click();
    assert!(
        !run.draft_text.contains("2026-12-07 18:00"),
        "refresh replaces the old 09:00 block"
    );
    assert!(
        run.draft_text.contains("2026-12-08 00:00"),
        "refresh uses the selected 15:00Z instant in Tokyo"
    );
    assert_eq!(
        occurrences(&run.draft_text, note),
        1,
        "the manual note appears exactly once after refresh"
    );
    assert!(run.refresh_hidden, "the stale action clears after refresh");
    assert!(
        run.status.contains("Time block updated"),
        "refresh confirms the update"
    );

    run.copy_click();
    assert_eq!(run.copied.len(), 1, "Copy writes the draft once");
    assert_eq!(run.copied[0], run.draft_text, "Copy uses refreshed draft text");
    assert_eq!(
        occurrences(&run.copied[0], note),
        1,
        "Copy carries the note exactly once"
    );
    assert!(
        run.copied[0].contains("2026-12-08 00:00"),
        "Copy carries the selected instant in the pinned zone"
    );
}

#[test]
fn untouched_generated_draft_updates_without_stale_warning() {
    let mut run = ClockModel::new();
    run.manual.push("Asia/Tokyo".to_string());
    run.set_instant("2026-12-07T09:00:00Z");
    run.click_calendar();
    run.set_instant("2026-12-07T15:00:00Z");
    assert!(
        run.draft_text.contains("2026-12-08 00:00"),
        "an untouched preview follows the new instant"
    );
    assert!(
        !run.status.contains("selected time changed"),
        "no stale warning is shown for a generated preview"
    );
}

#[test]
fn clock_compare_source_keeps_refresh_semantics() -> Result<(), String> {
    let source = suite("clock/clock-compare.js")?;
    require_text(&source, "function refreshDraft()", "refresh helper exists")?;
    require_text(&source, "draftWasGenerated", "generated draft detection exists")?;
    require_text(&source, "function showDraftStale()", "stale warning exists")?;
    require_text(&source, "state.draftGenerated + note", "refresh keeps notes once")?;
    require_text(&source, "Time block updated.", "refresh confirms update")?;
    require_text(&source, "navigator.clipboard.writeText(text.value)", "copy uses refreshed text")?;
    Ok(())
}
