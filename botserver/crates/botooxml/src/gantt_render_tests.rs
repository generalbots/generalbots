use crate::gantt::{
    GanttRenderRequest, GanttTask, ScheduleResult, TaskConstraint, WorkCalendar,
    MAX_GANTT_MESSAGE_BYTES,
};

use super::render_gantt;

const RENDER_FIXTURE: &str = include_str!("../scripts/fixtures/gantt-render-parity.txt");

fn fixture_pairs() -> Vec<(&'static str, &'static str)> {
    let mut lines = RENDER_FIXTURE
        .lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'));
    let mut cases = Vec::new();
    while let (Some(request), Some(expected)) = (lines.next(), lines.next()) {
        cases.push((request, expected));
    }
    assert!(lines.next().is_none(), "fixture has unmatched request line");
    cases
}

fn response_text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).trim_end_matches('\n').to_string()
}

#[test]
fn gantt_render_bridge_native_wasm_fixture_parity() {
    let cases = fixture_pairs();
    assert_eq!(cases.len(), 9);
    for (request, expected) in cases {
        let input = request.as_bytes();
        let snapshot = input.to_vec();
        let actual = GanttRenderRequest::run_render_request(input);
        assert_eq!(response_text(&actual), expected, "request {request}");
        assert_eq!(input, snapshot.as_slice(), "request bytes stay unchanged");
    }
}

#[test]
fn gantt_render_codec_is_deterministic_and_stateless_across_calls() {
    let (request, expected) = fixture_pairs()[0];
    let first = GanttRenderRequest::run_render_request(request.as_bytes());
    let malformed = GanttRenderRequest::run_render_request(b"GBGR1|view=bad");
    assert_eq!(response_text(&malformed), "GBGR1|status=error|code=malformed_encoding");
    let second = GanttRenderRequest::run_render_request(request.as_bytes());
    assert_eq!(first, second);
    assert_eq!(response_text(&second), expected);
}

#[test]
fn gantt_render_codec_enforces_strict_input_and_count_limits() {
    let oversized = vec![b'a'; MAX_GANTT_MESSAGE_BYTES + 1];
    assert_eq!(
        response_text(&GanttRenderRequest::run_render_request(&oversized)),
        "GBGR1|status=error|code=too_large"
    );
    let (request, _) = fixture_pairs()[0];
    let with_extra_field = format!("{request}|extra=1");
    assert_eq!(
        response_text(&GanttRenderRequest::run_render_request(with_extra_field.as_bytes())),
        "GBGR1|status=error|code=malformed_encoding"
    );
    let mut tasks = String::new();
    for uid in 1..=401u32 {
        tasks.push_str(&format!("|task={uid};;0;0;0;0;;;;;;0;none"));
    }
    let too_many = format!(
        "GBGR1|view=0:0:day:36000:0:40:1:1:120:80|calendar=1111100:{tasks}"
    );
    assert!(too_many.len() <= MAX_GANTT_MESSAGE_BYTES);
    assert_eq!(
        response_text(&GanttRenderRequest::run_render_request(too_many.as_bytes())),
        "GBGR1|status=error|code=too_large"
    );
    let holidays = (0..=64).map(|day| day.to_string()).collect::<Vec<_>>().join(",");
    let too_many_holidays = format!(
        "GBGR1|view=0:0:day:36000:0:40:1:1:120:80|calendar=1111100:{holidays}"
    );
    assert_eq!(
        response_text(&GanttRenderRequest::run_render_request(too_many_holidays.as_bytes())),
        "GBGR1|status=error|code=too_large"
    );
    let name_hex = "61".repeat(20);
    let mut dense_tasks = String::new();
    for uid in 1..=190u32 {
        dense_tasks.push_str(&format!(
            "|task={uid};{name_hex};0;0;0;0;;;;;;0;none"
        ));
    }
    let oversized_output = format!(
        "GBGR1|view=0:0:day:36000:0:190:0:0:10:190|calendar=1111100:{dense_tasks}"
    );
    assert!(oversized_output.len() <= MAX_GANTT_MESSAGE_BYTES);
    assert_eq!(
        response_text(&GanttRenderRequest::run_render_request(oversized_output.as_bytes())),
        "GBGR1|status=error|code=too_large"
    );
}

#[test]
fn gantt_render_geometry_keeps_source_schedule_and_actuals_unchanged() {
    let mut calendar = WorkCalendar::standard();
    calendar.holidays.insert(0);
    let schedule = ScheduleResult {
        tasks: vec![GanttTask {
            uid: 7,
            name: "Tracked".to_string(),
            start_day: 1,
            end_day: 3,
            is_milestone: false,
            is_critical: true,
            baseline: Some(crate::gantt::BaselineBar {
                start_day: 0,
                end_day: 2,
            }),
            actual_start_day: Some(1),
            actual_end_day: Some(2),
            parent_uid: None,
            depth: 0,
            constraint: Some(TaskConstraint::MustStartOn(1)),
        }],
        dependencies: Vec::new(),
        calendar,
    };
    let snapshot = schedule.clone();
    let request = GanttRenderRequest::new(-1, 4, crate::gantt::GanttZoom::Day);
    let geometry = render_gantt(&schedule, &request);
    assert!(geometry.is_ok());
    if let Ok(geometry) = geometry {
        assert_eq!(geometry.rendered_rows, 1);
        assert_eq!(geometry.rows[0].uid, 7);
    }
    assert_eq!(schedule, snapshot);
    assert_eq!(schedule.tasks[0].actual_start_day, Some(1));
    assert_eq!(schedule.tasks[0].actual_end_day, Some(2));
    assert!(schedule.tasks[0].baseline.is_some());
}
