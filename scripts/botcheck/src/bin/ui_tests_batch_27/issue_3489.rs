//! Port of `botui/ui/suite/tests/issue_3489_offline.js` (#3489).

#[cfg(test)]
mod tests {
    use crate::batch::read_repo;
    use regex::Regex;

    fn between<'a>(source: &'a str, start: &str, end: &str) -> &'a str {
        let Some(start_at) = source.find(start) else {
            return "";
        };
        let rest = &source[start_at + start.len()..];
        match rest.find(end) {
            Some(end_at) => &rest[..end_at],
            None => rest,
        }
    }

    #[test]
    fn automations_source_contract() {
        let html = read_repo("botui/ui/suite/automations/automations.html");
        let runs = read_repo("botui/ui/suite/automations/automations-runs.js");
        let css = read_repo("botui/ui/suite/automations/automations-runs.css");

        assert!(html.contains("id=\"auto-run-inspector\""));
        assert!(html.contains("role=\"dialog\""));
        assert!(html.contains("aria-modal=\"false\""));
        assert!(runs.contains("function pathNodes(run)"));
        assert!(runs.contains("planOf(run)"));
        assert!(runs.contains("outcomesOf(run)"));
        assert!(runs.contains("vm_seconds"));
        assert!(runs.contains("fmtSeconds(node.duration)"));
        assert!(
            (runs.contains("function skipped(") && runs.contains("status: \"skipped\""))
                || runs.contains("\"skipped\"")
        );
        assert!(runs.contains("function redact(value)"));
        assert!(runs.contains("$1[redacted]"));
        assert!(runs.contains("[redacted-email]"));
        assert!(runs.contains("Preview only. Nothing is sent or executed."));
        assert!(runs.contains("STATE.preview = true"));
        assert!(!Regex::new(r"STATE\.preview = true[\s\S]{0,200}fetch\(")
            .expect("valid regex")
            .is_match(&runs));

        assert!(runs.contains("function sideEffects(run)"));
        assert!(runs.contains("Side effects that would repeat"));
        assert!(runs.contains("No side effects would repeat."));
        assert!(runs.contains("automations-retry-unsupported"));
        assert!(Regex::new("Targeted retry is not available for this run")
            .expect("valid regex")
            .is_match(&runs));
        assert!(runs.contains("data-auto-run-retry=\"1\" disabled aria-disabled=\"true\""));
        assert!(
            runs.contains("A second click cannot")
                || (runs.contains("data-auto-run-retry") && runs.contains("STATE.notice"))
        );
        assert!(runs.contains("function onClick(event)"));
        assert!(runs.contains("target.hasAttribute(\"data-auto-run-preview\")"));

        assert!(html.contains("/suite/js/entity-chat.js"));
        assert!(html.contains("/suite/css/entity-chat.css"));
        assert!(runs.contains("window.GBEntityChat.handoff(\"automations\""));
        assert!(runs.contains("\"Run {run}, step {step}\""));
        assert!(runs.contains("String(run.id).slice(0, 8)"));
        assert!(runs.contains(
            "checkAccess: function () { return Boolean(STATE.run && findRun(STATE.run.id)); }"
        ));
        let ask_section = between(&runs, "function askAbout", "function onClick");
        assert!(!Regex::new(r"(?i)payload|credentials?|api[_-]?key|Bearer|secret")
            .expect("valid regex")
            .is_match(ask_section));
        assert!(!Regex::new(r"sendMessage\s*\(|\.send\s*\(|requestSubmit\s*\(")
            .expect("valid regex")
            .is_match(&runs));
        assert!(runs.contains("gb-chat-return-context"));
        assert!(runs.contains("app: \"automations\""));

        assert!(runs.contains("STATE.lastFocus = document.activeElement"));
        assert!(runs.contains("STATE.lastFocus.focus()"));
        assert!(runs.contains("tabindex=\"0\""));
        assert!(runs.contains("aria-live=\"polite\""));
        let combined = format!("{html}{runs}");
        assert!(!Regex::new(r"(^|[^.\w$])alert\s*\(")
            .expect("valid regex")
            .is_match(&combined));
        assert!(css.contains("@media (max-width: 639px)"));
        assert!(css.contains("@media (max-width: 900px)"));
        assert!(runs.contains("data-auto-run-close"));
        assert!(runs.contains("Close run history"));
    }
}
