use super::support::{regex, require_text, suite};

const WHOLE_NUMBER: &str = "Enter whole numbers for minutes and seconds.";
const MIN_RANGE: &str = "Minutes must be a whole number between 0 and 999.";
const SEC_RANGE: &str = "Seconds must be a whole number between 0 and 59.";
const POSITIVE: &str = "Enter a duration greater than zero.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Field {
    Min,
    Sec,
}

#[derive(Clone, Debug)]
struct ReadResult {
    ok: bool,
    total_ms: i64,
    field: Option<Field>,
    error: String,
}

struct TimerModel {
    min: String,
    sec: String,
    display: String,
    error_text: String,
    error_hidden: bool,
    min_invalid: Option<String>,
    sec_invalid: Option<String>,
    focused: Option<Field>,
    total_ms: i64,
    remaining_ms: i64,
    running: bool,
    deadline: i64,
    now: i64,
}

enum Parsed {
    Number,
    Range,
    Value(i64),
}

fn parse_whole(raw: &str, min: i64, max: i64) -> Parsed {
    let bytes = raw.as_bytes();
    if bytes.is_empty() {
        return Parsed::Number;
    }
    let digits_start = if bytes[0] == b'-' { 1 } else { 0 };
    if digits_start >= bytes.len() || !bytes[digits_start..].iter().all(|byte| byte.is_ascii_digit()) {
        return Parsed::Number;
    }
    let value = match raw.parse::<i64>() {
        Ok(parsed) => parsed,
        Err(_) => return Parsed::Range,
    };
    if value.unsigned_abs() > 9_007_199_254_740_991 || value < min || value > max {
        return Parsed::Range;
    }
    Parsed::Value(value)
}

fn read_whole(value: &str, min: i64, max: i64) -> Parsed {
    parse_whole(value.trim(), min, max)
}

impl TimerModel {
    fn boot() -> Self {
        let mut timer = Self {
            min: "5".to_string(),
            sec: "0".to_string(),
            display: String::new(),
            error_text: String::new(),
            error_hidden: true,
            min_invalid: None,
            sec_invalid: None,
            focused: None,
            total_ms: 0,
            remaining_ms: 0,
            running: false,
            deadline: 0,
            now: 0,
        };
        timer.reset_from_inputs();
        timer
    }

    fn read_inputs(&self) -> ReadResult {
        let minutes = read_whole(&self.min, 0, 999);
        let minutes_value = match minutes {
            Parsed::Value(value) => value,
            Parsed::Number => {
                return ReadResult {
                    ok: false,
                    total_ms: 0,
                    field: Some(Field::Min),
                    error: WHOLE_NUMBER.to_string(),
                }
            }
            Parsed::Range => {
                return ReadResult {
                    ok: false,
                    total_ms: 0,
                    field: Some(Field::Min),
                    error: MIN_RANGE.to_string(),
                }
            }
        };
        let seconds = read_whole(&self.sec, 0, 59);
        let seconds_value = match seconds {
            Parsed::Value(value) => value,
            Parsed::Number => {
                return ReadResult {
                    ok: false,
                    total_ms: 0,
                    field: Some(Field::Sec),
                    error: WHOLE_NUMBER.to_string(),
                }
            }
            Parsed::Range => {
                return ReadResult {
                    ok: false,
                    total_ms: 0,
                    field: Some(Field::Sec),
                    error: SEC_RANGE.to_string(),
                }
            }
        };
        let total_ms = minutes_value * 60_000 + seconds_value * 1_000;
        if total_ms <= 0 {
            return ReadResult {
                ok: false,
                total_ms: 0,
                field: Some(Field::Min),
                error: POSITIVE.to_string(),
            };
        }
        ReadResult {
            ok: true,
            total_ms,
            field: None,
            error: String::new(),
        }
    }

    fn show_error(&mut self, result: &ReadResult) {
        if result.ok {
            self.min_invalid = Some("false".to_string());
            self.sec_invalid = Some("false".to_string());
        } else {
            self.min_invalid = Some(if result.field == Some(Field::Min) { "true" } else { "false" }.to_string());
            self.sec_invalid = Some(if result.field == Some(Field::Sec) { "true" } else { "false" }.to_string());
        }
        if result.ok {
            self.error_text.clear();
            self.error_hidden = true;
        } else {
            self.error_text = result.error.clone();
            self.error_hidden = false;
        }
    }

    fn render_timer(&mut self, remaining_ms: i64) {
        let total_seconds = (remaining_ms + 999) / 1000;
        let minutes = total_seconds / 60;
        let seconds = total_seconds % 60;
        self.display = format!("{minutes:02}:{seconds:02}");
    }

    fn apply_inputs(&mut self) -> ReadResult {
        let result = self.read_inputs();
        self.show_error(&result);
        self.total_ms = if result.ok { result.total_ms } else { 0 };
        self.remaining_ms = self.total_ms;
        if !result.ok {
            self.display = "--:--".to_string();
            return result;
        }
        self.render_timer(self.remaining_ms);
        result
    }

    fn pause(&mut self) {
        self.running = false;
    }

    fn tick(&mut self) {
        let remaining = if self.deadline > self.now {
            self.deadline - self.now
        } else {
            0
        };
        self.remaining_ms = remaining;
        if remaining == 0 {
            self.pause();
        }
        self.render_timer(remaining);
    }

    fn start_or_pause(&mut self) {
        if self.running {
            self.pause();
            return;
        }
        if self.remaining_ms <= 0 {
            let result = self.apply_inputs();
            if !result.ok {
                if let Some(field) = result.field {
                    self.focused = Some(field);
                }
                return;
            }
        }
        self.deadline = self.now + self.remaining_ms;
        self.running = true;
        self.tick();
    }

    fn reset_from_inputs(&mut self) {
        self.pause();
        self.apply_inputs();
    }

    fn set_inputs(&mut self, minutes: &str, seconds: &str) {
        self.min = minutes.to_string();
        self.sec = seconds.to_string();
        if !self.running {
            self.apply_inputs();
        }
    }

    fn sec_focused(&self) -> bool {
        self.focused == Some(Field::Sec)
    }
}

#[test]
fn clock_timer_static_contract() {
    let html = suite("clock/clock.html");
    let source = regex(r#"<p[^>]*id="gb-clock-t-error"[^>]*role="alert"[^>]*aria-live="assertive""#);
    assert!(
        source.is_match(&html),
        "timer ships an assertive inline error region"
    );
    require_text(&html, "id=\"gb-clock-t-error\"", "clock.html error node");
    let modes = suite("clock/clock-modes.js");
    require_text(&modes, "function readWholeField", "clock validates whole fields");
    require_text(&modes, r"/^-?\d+$/.test(raw)", "clock rejects exponent notation");
    require_text(&modes, "clock-timer-seconds-range", "clock localizes seconds range");
    require_text(&modes, "aria-invalid", "clock marks invalid fields");
}

#[test]
fn clock_timer_validation_behavior() {
    let mut ctx = TimerModel::boot();
    assert_eq!(ctx.display, "05:00", "default 5 minutes previews as 05:00");

    ctx.set_inputs("0", "1e1");
    assert_eq!(ctx.display, "--:--", "1e1 is rejected instead of 1 second");
    assert!(!ctx.error_hidden && !ctx.error_text.is_empty(), "1e1 shows explanation");
    assert_eq!(ctx.sec_invalid.as_deref(), Some("true"), "invalid seconds marked");
    ctx.start_or_pause();
    assert!(!ctx.running && ctx.total_ms == 0, "invalid duration cannot start");

    ctx.set_inputs("2", "-30");
    assert_eq!(ctx.display, "--:--", "negative seconds do not preview");
    assert_eq!(ctx.sec_invalid.as_deref(), Some("true"), "negative seconds marked");
    ctx.start_or_pause();
    assert!(!ctx.running, "negative seconds cannot start");
    assert!(ctx.sec_focused(), "starting invalid timer focuses invalid field");
    assert!(
        ctx.error_text.contains("between 0 and 59"),
        "seconds range error explains valid range"
    );

    ctx.set_inputs("1.5", "0");
    assert_eq!(ctx.display, "--:--", "fractional minutes rejected");
    assert_eq!(ctx.min_invalid.as_deref(), Some("true"), "fractional minutes marked");

    ctx.set_inputs("0", "90");
    assert_eq!(ctx.display, "--:--", "90 seconds rejected");
    assert!(ctx.error_text.contains("between 0 and 59"), "90 seconds explains range");

    ctx.set_inputs("1000", "0");
    assert_eq!(ctx.min_invalid.as_deref(), Some("true"), "minutes above 999 rejected");

    ctx.set_inputs("0", "0");
    assert!(!ctx.error_hidden, "zero duration shows error");
    assert!(
        ctx.error_text.contains("greater than zero"),
        "zero duration explains positive requirement"
    );
    ctx.start_or_pause();
    assert!(!ctx.running, "zero duration cannot start");

    ctx.set_inputs("0", "10");
    assert_eq!(ctx.display, "00:10", "10 seconds previews as 00:10");
    assert!(ctx.error_hidden && ctx.error_text.is_empty(), "correcting clears error");
    assert_eq!(ctx.min_invalid.as_deref(), Some("false"), "minutes marker cleared");
    assert_eq!(ctx.sec_invalid.as_deref(), Some("false"), "seconds marker cleared");
    ctx.start_or_pause();
    assert!(ctx.running, "valid timer starts");
    assert_eq!(ctx.total_ms, 10_000, "started duration uses full 10 seconds");
    assert_eq!(ctx.display, "00:10", "countdown preview matches duration");

    ctx.pause();
    ctx.set_inputs("2", "-30");
    ctx.reset_from_inputs();
    assert!(!ctx.running, "reset stops invalid timer");
    assert_eq!(ctx.display, "--:--", "reset keeps invalid display visible");
    assert!(!ctx.error_hidden, "reset keeps invalid error visible");

    ctx.set_inputs("1", "5");
    ctx.reset_from_inputs();
    assert_eq!(ctx.display, "01:05", "reset previews valid 01:05");
    assert!(ctx.error_hidden, "reset hides error for valid input");
}
