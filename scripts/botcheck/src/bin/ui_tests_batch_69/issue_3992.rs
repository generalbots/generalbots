use super::gantt_model::{GanttDomState, GanttTask};
use super::plan_calendar::{ny_add_days, ny_timestamp_ms, CivilDate};
use super::support::{
    matches, read, require_absent, require_locale_key, require_match, require_text,
    slice_between, suite, LOCALES,
};

#[derive(Clone, PartialEq, Eq)]
enum ElChild {
    Number(i32),
    Text(&'static str),
    Node(&'static str),
    Null,
}

#[derive(Debug, PartialEq, Eq)]
struct SimpleEl {
    tag: &'static str,
    text: String,
    first_child_node_type: u32,
    first_child_existing: bool,
}

fn strict_append_child(child: &ElChild) -> Result<(), String> {
    match child {
        ElChild::Node(_) => Ok(()),
        _ => Err(
            "Failed to execute 'appendChild' on 'Node': parameter 1 is not of type 'Node'."
                .to_string(),
        ),
    }
}

fn el(tag: &'static str, children: &[ElChild]) -> SimpleEl {
    let mut text = String::new();
    let mut first_child_node_type = 0;
    let mut first_child_existing = false;
    let mut first = true;
    for child in children {
        match child {
            ElChild::Null => continue,
            ElChild::Node(_) => {
                if first {
                    first_child_node_type = 1;
                    first_child_existing = true;
                }
            }
            ElChild::Text(value) => {
                if first {
                    first_child_node_type = 3;
                }
                text.push_str(value);
            }
            ElChild::Number(value) => {
                if first {
                    first_child_node_type = 3;
                }
                text.push_str(&value.to_string());
            }
        }
        first = false;
    }
    SimpleEl {
        tag,
        text,
        first_child_node_type,
        first_child_existing,
    }
}

fn at(year: i32, month: u32, day: u32) -> i64 {
    ny_timestamp_ms(CivilDate::new(year, month, day), 12, 0)
}

fn today() -> i64 {
    ny_timestamp_ms(CivilDate::new(2026, 12, 15), 12, 0)
}

fn task(
    id: &str,
    title: &str,
    status: &str,
    priority: &str,
    start: i64,
    end: i64,
    progress: i64,
    assignee: &str,
) -> GanttTask {
    GanttTask {
        id: id.to_string(),
        title: title.to_string(),
        status: status.to_string(),
        priority: priority.to_string(),
        start,
        end,
        progress,
        assignee: assignee.to_string(),
    }
}

#[test]
fn el_renders_zero_as_text_node_and_preserves_real_nodes() {
    let zero = el("span", &[ElChild::Number(0)]);
    assert_eq!(zero.text, "0");
    assert_eq!(zero.first_child_node_type, 3);
    let number = el("span", &[ElChild::Number(21)]);
    assert_eq!(number.text, "21");
    let holder = el(
        "span",
        &[
            ElChild::Node("em"),
            ElChild::Text("tail"),
            ElChild::Number(7),
        ],
    );
    assert!(holder.first_child_existing);
    assert_eq!(holder.text, "tail7");
    assert_eq!(holder.first_child_node_type, 1);
    let source = suite("plan/modules/01_state_helpers.js");
    require_absent(
        &source,
        r#"appendChild\(typeof c === "string""#,
        "the old string-only branch is gone",
    );
    require_text(
        &source,
        "const isNode = typeof c === \"object\" && typeof c.nodeType === \"number\";",
        "el recognizes node children",
    );
    require_text(
        &source,
        "n.appendChild(isNode ? c : document.createTextNode(String(c)));",
        "el converts text/number children",
    );
    assert!(strict_append_child(&ElChild::Number(21)).is_err());
    assert!(strict_append_child(&ElChild::Node("em")).is_ok());
}

#[test]
fn populated_gantt_renders_headers_rows_and_dates() {
    let tasks = vec![
        task(
            "t1",
            "Launch",
            "inprogress",
            "high",
            at(2026, 1, 29),
            at(2026, 2, 3),
            40,
            "Ana",
        ),
        task(
            "t2",
            "Review",
            "todo",
            "medium",
            at(2026, 2, 2),
            at(2026, 2, 5),
            0,
            "Bruno",
        ),
    ];
    let mut state = GanttDomState::new();
    assert!(state.render(&tasks, today(), false));
    let view = match state.view.as_ref() {
        Some(view) => view,
        None => {
            assert!(false, "gantt view missing");
            return;
        }
    };
    assert!(!view.scroll_label.is_empty());
    assert_eq!(view.rows.len(), 2);
    assert!(view.headers.len() >= 8);
    assert!(view.headers.iter().all(|h| h.is_text_node));
    assert!(view
        .headers
        .iter()
        .all(|h| !h.day_num.is_empty() && h.day_num.chars().all(|c| c.is_ascii_digit())));
    let numbers: Vec<String> = view.headers.iter().map(|h| h.day_num.clone()).collect();
    assert!(numbers.join(",").contains("29,30,31,1"));
    let first = &view.rows[0];
    assert!(first.label_dates.contains('/'));
    assert_eq!(first.bar.id, "t1");
    assert_eq!(first.bar.role, "button");
    assert_eq!(first.bar.tabindex, "0");
    assert!(first.bar.aria_label.contains("Launch"));
    assert!(first.label_meta.contains("40%"));
}

#[test]
fn failed_render_keeps_previous_view_and_offers_retry() {
    let base = today();
    let tasks = vec![
        task(
            "n1",
            "Design",
            "todo",
            "medium",
            ny_add_days(base, -1),
            ny_add_days(base, 2),
            10,
            "",
        ),
        task(
            "n2",
            "Build",
            "inprogress",
            "high",
            base,
            ny_add_days(base, 4),
            55,
            "",
        ),
    ];
    let mut state = GanttDomState::new();
    assert!(state.render(&tasks, base, false));
    let previous = state.view.clone();
    let previous_text = state.view_text();
    assert!(previous.is_some());
    assert!(!state.render(&tasks, base, true));
    assert_eq!(state.view, previous);
    assert_eq!(state.view_text(), previous_text);
    match state.failure.as_ref() {
        Some(failure) => {
            assert_eq!(failure.role, "status");
            assert_eq!(failure.aria_live, "polite");
            assert!(!failure.retry_label.is_empty());
        }
        None => assert!(false, "failure status missing"),
    }
    state.retry(&tasks, base);
    assert!(state.failure.is_none());
    match state.view.as_ref() {
        Some(view) => {
            assert_eq!(view.rows.len(), 2);
            assert_ne!(Some(view), previous.as_ref());
        }
        None => assert!(false, "retry view missing"),
    }
}

#[test]
fn empty_plan_renders_empty_state_without_failure_banner() {
    let mut state = GanttDomState::new();
    assert!(state.render(&[], today(), false));
    assert!(state.failure.is_none());
    match state.view.as_ref() {
        Some(view) => assert!(view.empty),
        None => assert!(false, "empty view missing"),
    }
}

#[test]
fn selection_survives_rebuild_and_repaints() {
    let base = today();
    let tasks = vec![
        task("s1", "One", "todo", "low", base, ny_add_days(base, 2), 0, ""),
        task(
            "s2",
            "Two",
            "todo",
            "low",
            ny_add_days(base, 1),
            ny_add_days(base, 3),
            0,
            "",
        ),
    ];
    let mut state = GanttDomState::new();
    assert!(state.render(&tasks, base, false));
    state.select("s2");
    assert!(matches!(state.bar("s2").map(|b| b.selected), Some(true)));
    assert!(state.render(&tasks, base, false));
    assert!(state.bar("s2").is_some());
    state.select("s2");
    assert!(matches!(state.bar("s2").map(|b| b.selected), Some(true)));
}

#[test]
fn render_gantt_builds_offscreen_and_catalogs_and_styles_hold() {
    let source = suite("plan/modules/02_render.js");
    let fn_source = slice_between(&source, "function renderGantt()", "function renderList()");
    match fn_source {
        Some(fragment) => {
            require_text(fragment, "try", "renderGantt has try");
            require_text(
                fragment,
                "replaceContent(root, view)",
                "swap happens after successful build",
            );
            assert!(!fragment.contains("root.innerHTML = \"\""));
            require_text(fragment, "showGanttFailure(root)", "failure keeps previous view");
        }
        None => assert!(false, "renderGantt body missing"),
    }
    let build = slice_between(&source, "function buildGantt()", "function renderGantt()");
    match build {
        Some(fragment) => assert!(!fragment.contains("root.appendChild")),
        None => assert!(false, "buildGantt body missing"),
    }
    require_text(&source, "\"plan-gantt-render-failed\"", "renderer uses failure key");
    require_text(&source, "\"plan-gantt-retry\"", "renderer uses retry key");
    require_text(&source, "\"plan-gantt-timeline\"", "renderer uses timeline key");
    require_text(&source, "\"plan-gantt-bar-label\"", "renderer uses bar-label key");

    let keys = [
        "plan-gantt-timeline",
        "plan-gantt-render-failed",
        "plan-gantt-retry",
        "plan-gantt-bar-label",
    ];
    for locale in LOCALES {
        let catalog = read(&format!("botlib/locales/{locale}/suite-apps-extra.ftl"));
        for key in keys {
            let pattern = format!("(?m)^{key} = .+");
            assert!(matches(&catalog, &pattern), "{locale} is missing {key}");
        }
    }
    require_locale_key(
        "botlib/locales/{locale}/suite-apps-extra.ftl",
        "plan-gantt-timeline",
    );

    let css = suite("plan/plan.css");
    let scroll_start = match css.find(".plan-gantt-scroll {") { Some(index) => index, None => 0 };
    let scroll = &css[scroll_start..std::cmp::min(css.len(), scroll_start + 220)];
    require_match(scroll, r"overscroll-behavior-x:\s*contain", "horizontal scroll stays");
    require_match(scroll, r"max-width:\s*100%", "timeline cannot widen page");
    let row_start = match css.find(".plan-gantt-row {") { Some(index) => index, None => 0 };
    let row = &css[row_start..std::cmp::min(css.len(), row_start + 220)];
    require_match(row, r"min-height:\s*44px", "rows are 44px touch targets");
    require_text(&css, ".plan-gantt-bar:focus-visible", "bars show focus ring");
    require_text(&css, ".plan-gantt-status", "recovery status styled");
}
