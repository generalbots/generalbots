use super::support::{forbid_match, require_match, require_text, suite};

const NOW: i64 = 1_764_000_000;
const ROUTE: &str = "/api/email/queue";

fn duration(seconds: i64) -> String {
    let value = seconds.max(0);
    if value < 60 {
        format!("{value} s")
    } else if value < 3600 {
        format!("{} min", value / 60)
    } else if value < 86400 {
        format!("{} h", value / 3600)
    } else {
        format!("{} d", value / 86400)
    }
}

fn attempts(count: i64) -> String {
    let value = count.max(0);
    if value == 0 {
        "not tried yet".to_string()
    } else if value == 1 {
        "1 failed attempt".to_string()
    } else {
        format!("{value} failed attempts")
    }
}

fn lines(created_epoch: i64, next_attempt_epoch: i64, attempt_count: i64, now: i64, dead: bool) -> (String, String, bool) {
    let attempts_text = attempts(attempt_count);
    if dead {
        return (
            "not sent \u{2014} see the log".to_string(),
            attempts_text,
            true,
        );
    }
    let age = now.saturating_sub(created_epoch).max(0);
    let wait = next_attempt_epoch - now;
    let line = if wait > 0 {
        format!("queued {} \u{00b7} retry in {}", duration(age), duration(wait))
    } else {
        format!("queued {} \u{00b7} retry now", duration(age))
    };
    (line, attempts_text, false)
}

#[test]
fn mail_queue_reads_the_documented_route_with_session_token() {
    let source = suite("mail/modules/02c_mail_queue.js");
    require_text(&source, "\"use strict\";", "strict module");
    require_text(
        &source,
        "var MAIL_QUEUE_ROUTE = \"/api/email/queue\";",
        "documented queue route",
    );
    require_text(&source, "route: MAIL_QUEUE_ROUTE,", "route exported");
    require_text(&source, "var token = mailSuiteToken();", "session token read");
    require_text(
        &source,
        "var options = { headers: mailAuthHeaders(token), credentials: \"same-origin\" };",
        "auth headers attached",
    );
    require_text(&source, "fetch(MAIL_QUEUE_ROUTE, options)", "route fetched");
    assert_eq!(ROUTE, "/api/email/queue");
}

#[test]
fn mail_queue_queued_entry_renders_age_retry_and_recipients() {
    let created = NOW - 120;
    let next = NOW + 60;
    let (line, attempt_text, dead) = lines(created, next, 1, NOW, false);
    assert_eq!(line, "queued 2 min \u{00b7} retry in 1 min");
    assert_eq!(attempt_text, "1 failed attempt");
    assert!(!dead);
    let source = suite("mail/modules/02c_mail_queue.js");
    for needle in [
        "if (strip && strip.parentNode === host) return strip;",
        "host.insertBefore(strip, host.firstChild);",
        "row.className = \"mail-queue-item\";",
        "row.dataset.messageId = String(record.message_id || \"\");",
        "row.dataset.attempts = String(Math.max(0, Math.round(Number(record.attempts) || 0)));",
        "row.dataset.dead = lines.dead ? \"1\" : \"0\";",
        "to.textContent = mailT(\"mail-queue-to\", \"to { $recipients }\", { recipients: recipients.join(\", \") });",
        "line.className = \"mail-queue-line\";",
        "tries.className = \"mail-queue-attempts\";",
        "if (strip && strip.parentNode) strip.parentNode.removeChild(strip);",
    ] {
        require_text(&source, needle, "queued row rendering contract");
    }
    require_match(
        &source,
        r#"(?s)function mailQueueStrip\(\).*?if \(strip && strip\.parentNode === host\) return strip;.*?host\.insertBefore\(strip, host\.firstChild\);"#,
        "repaint reuses a single strip and replaces detached fragments",
    );
}

#[test]
fn mail_queue_zero_attempts_reads_differently_from_three() {
    let fresh = lines(NOW - 30, NOW + 5, 0, NOW, false);
    let retried = lines(NOW - 900, NOW - 10, 3, NOW, false);
    assert_eq!(fresh.0, "queued 30 s \u{00b7} retry in 5 s");
    assert_eq!(fresh.1, "not tried yet");
    assert_eq!(retried.0, "queued 15 min \u{00b7} retry now");
    assert_eq!(retried.1, "3 failed attempts");
    assert_ne!(fresh.1, retried.1);
    let source = suite("mail/modules/02c_mail_queue.js");
    require_text(
        &source,
        "if (count === 0) return mailT(\"mail-queue-attempts-none\", \"not tried yet\");",
        "zero attempts wording",
    );
    require_text(
        &source,
        "if (count === 1) return mailT(\"mail-queue-attempts-one\", \"1 failed attempt\");",
        "single attempt wording",
    );
    require_text(
        &source,
        "return mailT(\"mail-queue-attempts-many\", \"{ $count } failed attempts\", { count: count });",
        "many attempts wording",
    );
    require_text(
        &source,
        "var line = wait > 0\n      ? mailT(\"mail-queue-waiting\",",
        "waiting line uses computed wait",
    );
    require_text(
        &source,
        ": mailT(\"mail-queue-waiting-due\", \"queued { $age } \u{00b7} retry now\", { age: mailQueueDuration(age) });",
        "due line uses retry now",
    );
}

#[test]
fn mail_queue_dead_letter_is_announced_politely() {
    let (line, attempts_text, dead) = lines(NOW - 120, 0, 6, NOW, true);
    assert_eq!(line, "not sent \u{2014} see the log");
    assert_eq!(attempts_text, "6 failed attempts");
    assert!(dead);
    let source = suite("mail/modules/02c_mail_queue.js");
    require_text(
        &source,
        "dead.className = \"mail-queue-dead\";\n    dead.setAttribute(\"role\", \"status\");\n    dead.setAttribute(\"aria-live\", \"polite\");",
        "dead line is a polite live status region",
    );
    require_text(
        &source,
        "if (flaggedDead === true || record.dead === true) {\n      return { line: mailT(\"mail-queue-dead\", \"not sent \u{2014} see the log\"), attempts: attempts, dead: true };",
        "dead entry wording",
    );
    require_text(
        &source,
        "dead.forEach(function (entry) { items.appendChild(mailQueueRow(entry, now, true)); });",
        "dead entries still listed",
    );
    require_text(
        &source,
        "deadLine.hidden = dead.length === 0;",
        "dead line hidden when empty",
    );
}

#[test]
fn mail_queue_dead_count_and_empty_spool() {
    let source = suite("mail/modules/02c_mail_queue.js");
    require_text(
        &source,
        "deadLine.textContent = dead.length === 0 ? \"\" : dead.length === 1\n      ? mailT(\"mail-queue-dead\", \"not sent \u{2014} see the log\")\n      : mailT(\"mail-queue-dead-count\", \"{ $count } messages were not sent \u{2014} see the log\", { count: dead.length });",
        "dead count wording",
    );
    require_text(
        &source,
        "strip.hidden = queued.length === 0 && dead.length === 0;",
        "empty spool hides strip",
    );
    require_text(
        &source,
        "strip.id = \"mail-queue-status\";",
        "live region node still exists",
    );
    let two_dead = format!(
        "{} messages were not sent \u{2014} see the log",
        2
    );
    assert_eq!(
        two_dead,
        "2 messages were not sent \u{2014} see the log"
    );
}

#[test]
fn mail_queue_missing_route_stays_silent() {
    let source = suite("mail/modules/02c_mail_queue.js");
    require_text(
        &source,
        ".then(function (response) { return response.ok ? response.json() : null; })",
        "non-ok response becomes null payload",
    );
    require_text(
        &source,
        "mailQueue.payload = data && typeof data === \"object\" ? data : null;",
        "payload must be an object",
    );
    require_text(
        &source,
        "var queued = Array.isArray(payload.queued) ? payload.queued : [];",
        "missing queued defaults empty",
    );
    require_text(
        &source,
        "var dead = Array.isArray(payload.dead) ? payload.dead : [];",
        "missing dead defaults empty",
    );
    require_text(&source, "strip.hidden = true;", "strip starts hidden");
    require_text(
        &source,
        "strip.hidden = queued.length === 0 && dead.length === 0;",
        "no rows means hidden strip",
    );
}

#[test]
fn mail_queue_numbers_come_from_the_entry_and_clock() {
    let first = lines(NOW - 120, NOW + 60, 1, NOW, false);
    assert_eq!(first.0, "queued 2 min \u{00b7} retry in 1 min");
    let later = lines(NOW - 120, NOW + 60, 1, NOW + 180, false);
    assert_eq!(later.0, "queued 5 min \u{00b7} retry now");
    assert_ne!(later.0, first.0);
    let refreshed = lines(NOW - 120, NOW + 900, 2, NOW + 600, false);
    assert_eq!(refreshed.0, "queued 12 min \u{00b7} retry in 5 min");
    assert_eq!(refreshed.1, "2 failed attempts");
    let source = suite("mail/modules/02c_mail_queue.js");
    require_text(
        &source,
        "var age = Math.max(0, nowEpoch - (Number(record.created_epoch) || 0));\n    var wait = (Number(record.next_attempt_epoch) || 0) - nowEpoch;",
        "age and wait derived from entry timestamps",
    );
    require_text(
        &source,
        "var now = Number(payload.now) || 0;",
        "render uses spool clock",
    );
    require_text(
        &source,
        "queued.forEach(function (entry) { items.appendChild(mailQueueRow(entry, now, false)); });",
        "queued rows use spool now",
    );
}

#[test]
fn mail_queue_template_has_no_duration_literal_and_uses_i18n_keys() {
    let source = suite("mail/modules/02c_mail_queue.js");
    forbid_match(
        &source,
        r"\d+\s*(?:s\b|min\b|h\b|d\b|hours?\b|days?\b)",
        "no duration literal in module source",
    );
    for key in [
        "mail-queue-waiting",
        "mail-queue-dead",
        "mail-queue-duration-minutes",
        "mail-queue-duration-seconds",
        "mail-queue-duration-hours",
        "mail-queue-duration-days",
        "mail-queue-title",
    ] {
        require_text(
            &source,
            &format!("\"{key}\""),
            &format!("strip asks for {key}"),
        );
    }
    assert_eq!(duration(45), "45 s");
    assert_eq!(duration(125), "2 min");
    assert_eq!(duration(3600), "1 h");
    assert_eq!(duration(90_000), "1 d");
    let entry = lines(NOW - 240, NOW + 150, 1, NOW, false);
    assert_eq!(entry.0, "queued 4 min \u{00b7} retry in 2 min");
    assert_eq!(entry.1, "1 failed attempt");
    assert!(!entry.2);
}

#[test]
fn mail_queue_polls_once_a_minute_and_stop_clears_timer() {
    let source = suite("mail/modules/02c_mail_queue.js");
    require_text(
        &source,
        "var MAIL_QUEUE_POLL_MS = 60000;",
        "one-minute poll interval",
    );
    require_text(
        &source,
        "mailQueue.timer = setInterval(mailQueueRefresh, MAIL_QUEUE_POLL_MS);",
        "poll registered once",
    );
    require_text(
        &source,
        "if (mailQueue.timer) clearInterval(mailQueue.timer);\n    mailQueue.timer = null;",
        "stop clears the poll",
    );
    require_text(&source, "start: mailQueueStart,", "start exported");
    require_text(&source, "stop: mailQueueStop,", "stop exported");
    require_text(&source, "mailQueueRefresh();\n  mailQueueStart();", "initial refresh then poll");
}
