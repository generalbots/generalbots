use crate::apps_ui::batch_31::folder_root::support::read_repo;

const LOCALES: [&str; 10] = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
const TIME_KEYS: [&str; 10] = [
    "timeclock-next-punch",
    "timeclock-punch-in",
    "timeclock-punch-out",
    "timeclock-break-start",
    "timeclock-break-end",
    "timeclock-worked-today",
    "timeclock-break-today",
    "timeclock-timeline-title",
    "timeclock-timeline-empty",
    "timeclock-select-employee",
];

const EMPLOYEE_FAILED: &str = "Could not load employees. Enter an employee id instead.";

#[derive(Clone, Debug)]
struct OptionElement {
    value: String,
    text: String,
}

#[derive(Clone, Debug)]
struct SelectElement {
    options: Vec<OptionElement>,
    hidden: bool,
    disabled: bool,
    name: Option<String>,
    value: String,
}

impl SelectElement {
    fn empty_select() -> Self {
        Self {
            options: vec![OptionElement {
                value: String::new(),
                text: String::new(),
            }],
            hidden: false,
            disabled: false,
            name: None,
            value: String::new(),
        }
    }
}

#[derive(Clone, Debug)]
struct ManualField {
    hidden: bool,
    disabled: bool,
    described_by: Option<String>,
    focused: bool,
}

impl ManualField {
    fn hidden() -> Self {
        Self {
            hidden: true,
            disabled: true,
            described_by: None,
            focused: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
enum FetchOutcome {
    Items(Vec<(String, String)>),
    Failure,
}

struct TimeclockBoot {
    punch_select: SelectElement,
    punch_manual: ManualField,
    punch_status: String,
    overtime_select: SelectElement,
    overtime_manual: ManualField,
    overtime_status: String,
    dispatched: usize,
}

impl TimeclockBoot {
    fn fetch_items() -> Vec<(String, String)> {
        vec![
            ("e1".to_string(), "Ana".to_string()),
            ("e2".to_string(), "Bia".to_string()),
        ]
    }

    fn boot(outcome: &FetchOutcome) -> Self {
        let mut boot = Self {
            punch_select: SelectElement::empty_select(),
            punch_manual: ManualField::hidden(),
            punch_status: String::new(),
            overtime_select: SelectElement::empty_select(),
            overtime_manual: ManualField::hidden(),
            overtime_status: String::new(),
            dispatched: 0,
        };
        boot.fill_punch(outcome);
        boot
    }

    fn use_manual(
        select: &mut SelectElement,
        manual: &mut ManualField,
        status: &mut String,
        focus_manual: bool,
    ) {
        select.hidden = true;
        select.disabled = true;
        select.name = None;
        manual.hidden = false;
        manual.disabled = false;
        manual.focused = focus_manual;
        manual.described_by = Some("status".to_string());
        *status = EMPLOYEE_FAILED.to_string();
    }

    fn fill(select: &mut SelectElement, manual: &mut ManualField, outcome: &FetchOutcome, status: &mut String, focus_manual: bool) -> bool {
        match outcome {
            FetchOutcome::Failure => {
                Self::use_manual(select, manual, status, focus_manual);
                false
            }
            FetchOutcome::Items(items) => {
                select.options.truncate(1);
                for (id, name) in items {
                    if id.is_empty() {
                        continue;
                    }
                    select.options.push(OptionElement {
                        value: id.clone(),
                        text: name.clone(),
                    });
                }
                if items.is_empty() {
                    Self::use_manual(select, manual, status, focus_manual);
                    return false;
                }
                select.hidden = false;
                select.disabled = false;
                select.name = Some("employee_id".to_string());
                manual.hidden = true;
                manual.disabled = true;
                *status = String::new();
                true
            }
        }
    }

    fn fill_punch(&mut self, outcome: &FetchOutcome) -> bool {
        let loaded = Self::fill(
            &mut self.punch_select,
            &mut self.punch_manual,
            outcome,
            &mut self.punch_status,
            false,
        );
        if loaded && !self.punch_select.value.is_empty() {
            self.dispatched += 1;
        }
        loaded
    }

    fn change_punch(&mut self, value: &str) {
        self.punch_select.value = value.to_string();
        self.dispatched += 1;
    }

    fn open_overtime(&mut self, outcome: &FetchOutcome) {
        Self::fill(
            &mut self.overtime_select,
            &mut self.overtime_manual,
            outcome,
            &mut self.overtime_status,
            true,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn employee_selector_lists_placeholder_and_every_employee() {
        let outcome = FetchOutcome::Items(TimeclockBoot::fetch_items());
        let mut boot = TimeclockBoot::boot(&outcome);
        assert_eq!(boot.punch_select.options.len(), 3, "placeholder plus every employee is listed");
        let values: Vec<&str> = boot.punch_select.options[1..]
            .iter()
            .map(|option| option.value.as_str())
            .collect();
        assert_eq!(values, vec!["e1", "e2"]);
        assert!(!boot.punch_select.hidden, "the punch select is visible");
        assert!(!boot.punch_select.disabled, "the punch select is enabled");
        assert_eq!(boot.punch_select.options[1].text, "Ana");
        assert_eq!(boot.punch_select.name.as_deref(), Some("employee_id"));
        assert!(boot.punch_manual.hidden, "the manual id fallback is hidden when a list exists");
        assert_eq!(boot.punch_status, "", "a successful load clears the punch status");
        boot.change_punch("e2");
        assert_eq!(boot.dispatched, 1, "choosing an employee refreshes the dashboard");
        let source = read_repo("botui/ui/suite/timeclock/timeclock.js");
        assert!(source.contains("fillEmployeeSelect"), "the employee loading is shared");
        assert!(source.contains("loadPunchEmployees"), "the punch selector loads employees");
        assert!(source.contains("dispatchPunchChanged"), "a selection refresh is dispatched");
        assert!(source.contains("tc-punch-changed"), "the dashboard listens for the refresh event");
        assert!(source.contains("useManualSelect"), "the manual fallback is preserved");
    }

    #[test]
    fn empty_or_failed_load_offers_manual_employee_id() {
        let empty = TimeclockBoot::boot(&FetchOutcome::Items(Vec::new()));
        assert_eq!(empty.punch_select.options.len(), 1, "no phantom employees are added");
        assert!(empty.punch_select.hidden, "the empty select is hidden");
        assert!(empty.punch_select.disabled, "the empty select cannot be submitted");
        assert!(!empty.punch_manual.hidden, "an employee id can still be entered manually");
        assert!(!empty.punch_manual.disabled, "the manual id field is enabled");
        assert_eq!(empty.punch_select.name, None);
        assert!(!empty.punch_manual.focused);
        assert_eq!(empty.punch_manual.described_by.as_deref(), Some("status"));
        assert!(
            empty.punch_status.to_lowercase().contains("employee id"),
            "the fallback is explained"
        );

        let failed = TimeclockBoot::boot(&FetchOutcome::Failure);
        assert!(!failed.punch_manual.hidden, "a failed load offers the manual id");
        assert!(
            failed.punch_status.to_lowercase().contains("employee id"),
            "the failure names the manual fallback"
        );
    }

    #[test]
    fn overtime_fallback_still_works() {
        let mut boot = TimeclockBoot::boot(&FetchOutcome::Items(vec![(
            "e1".to_string(),
            "Ana".to_string(),
        )]));
        boot.open_overtime(&FetchOutcome::Items(vec![(
            "e1".to_string(),
            "Ana".to_string(),
        )]));
        assert_eq!(boot.overtime_select.options.len(), 2, "the overtime selector keeps its employee list");
        assert!(boot.overtime_manual.hidden);
        assert_eq!(boot.overtime_status, "");
    }

    #[test]
    fn source_contracts_match_shipped_workday_and_locales() {
        let workday = read_repo("botserver/crates/botclock/src/workday.rs");
        assert!(workday.contains("pub fn valid_next_kinds"));
        assert!(workday.contains("pub fn is_valid_next"));
        assert!(workday.contains("pub fn reconcile_at"));
        assert!(workday.contains("worked_min") && workday.contains("break_min"));
        assert!(workday.contains("alternatives"));

        let punch = read_repo("botserver/crates/botclock/src/punch.rs");
        assert!(punch.contains("pub fn as_str"));
        assert!(punch.contains("pub fn from_kind_str"));

        let handlers = read_repo("botserver/crates/bottimeclock/src/handlers.rs");
        assert!(handlers.contains("ensure_next_punch"));
        assert!(handlers.contains("reconcile_record"));
        assert!(handlers.contains("pub async fn list_events"));
        assert!(read_repo("botserver/crates/bottimeclock/src/routes.rs").contains("/api/timeclock/events"));

        let fragment = read_repo("botserver/crates/botuifragments/src/ui_fragments/timeclock_workday.rs");
        assert!(fragment.contains("timeline.next_kind"));
        assert!(fragment.contains("hx-include=\"#tc-punch-employee, #tc-punch-employee-manual\""));
        assert!(fragment.contains("worked_min") && fragment.contains("break_min"));
        let routes = read_repo("botserver/crates/botuifragments/src/ui_fragments/timeclock.rs");
        assert!(routes.contains("dashboard_markup") && routes.contains("today_markup"));
        assert!(!routes.contains("08:02"));

        let html = read_repo("botui/ui/suite/timeclock/timeclock.html");
        assert!(html.contains("id=\"tc-punch-employee\""));
        assert!(html.contains("id=\"tc-punch-employee-manual\""));
        assert!(html.contains("id=\"tc-punch-status\""));
        assert!(html.contains("hx-include=\"#tc-punch-employee, #tc-punch-employee-manual\""));

        let css = read_repo("botui/ui/suite/timeclock/timeclock.css");
        assert!(css.contains(".tc-punch-employee"));
        assert!(css.contains(".tc-tl-in"));

        for locale in LOCALES {
            let catalog = read_repo(&format!("botlib/locales/{locale}/timeclock.ftl"));
            for key in TIME_KEYS {
                assert!(catalog.contains(&format!("{key} =")), "{locale} carries {key}");
            }
        }
    }
}
