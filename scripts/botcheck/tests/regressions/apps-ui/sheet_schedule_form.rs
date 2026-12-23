//! Run the Scheduled reports form against its actual DOM listeners.

use rquickjs::{Context, Runtime};

const SCHEDULE: &str = include_str!(
    "../../../../../botui/ui/suite/sheet/js/modules-sheet-advanced/57_reporting_schedule.js"
);
const HARNESS: &str = r#"
const state = {schedules: []}, controls = {}, messages = [];
function element(tag, className, text) {
    return {
        tag, textContent: text, children: [], value: "",
        setAttribute() {},
        addEventListener(type, callback) { this[type] = callback; },
        appendChild(node) {
            if (tag === "select" && !this.children.length) this.value = node.value;
            if (tag === "label" && this.children.length) controls[this.children[0].textContent] = node;
            this.children.push(node);
        }
    };
}
const window = {
    gbFormatDateTime: date => "local " + date.getHours(),
    SheetReportingCore: {
        t: (key, fallback, params) => params ? params.when : key,
        parseRange: range => range === "A1:B2",
        element, mutate: edit => edit(state), state: () => state
    }
};
"#;
const SCENARIO: &str = r#"
const root = element("section");
window.SheetReportingSchedule.render(root, {
    setStatus: (message, error) => messages.push([message, error]),
    rerender() {}
});
const save = root.children[1].children.find(node => node.tag === "button");
const preview = root.children[2];
const freq = controls["sheet-rpt-sched-frequency"];
const enabled = controls["sheet-rpt-sched-enabled"];
const weekday = controls["sheet-rpt-sched-day"], day = controls["sheet-rpt-sched-dom"];
const actual = [preview.textContent, weekday.disabled, day.disabled, day.children.length];
freq.value = "monthly";
freq.change();
actual.push(weekday.disabled, day.disabled);
enabled.checked = false;
enabled.change();
actual.push(preview.textContent);
save.click();
controls["sheet-rpt-sched-name"].value = "Orders";
save.click();
controls["sheet-rpt-sched-range"].value = "A1:B2";
save.click();
controls["sheet-rpt-sched-recipients"].value = "team@example.test";
save.click();
JSON.stringify([actual, messages, state.schedules.length]);
"#;

#[test]
fn report_preview_and_validation_follow_form_input() -> Result<(), rquickjs::Error> {
    let runtime = Runtime::new()?;
    let context = Context::full(&runtime)?;
    let result = context.with(|ctx| {
        ctx.eval::<(), _>(HARNESS)?;
        ctx.eval::<(), _>(SCHEDULE)?;
        ctx.eval::<String, _>(SCENARIO)
    })?;
    assert_eq!(
        result,
        serde_json::json!([
            ["local 7", true, true, 28, true, false, ""],
            [
                ["sheet-rpt-policy-name-missing", true],
                ["sheet-rpt-invalid-range", true],
                ["sheet-rpt-policy-recipients-invalid", true],
                ["sheet-rpt-sched-added", false]
            ],
            1
        ])
        .to_string()
    );
    Ok(())
}
