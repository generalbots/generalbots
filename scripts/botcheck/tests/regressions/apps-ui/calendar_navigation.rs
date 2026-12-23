//! Regression for browsing the mini calendar independently of the main period.

use rquickjs::{Context, Runtime};

const CALENDAR: &str = include_str!("../../../../../botui/ui/suite/calendar/calendar.js");
const EVENTS: &str = include_str!("../../../../../botui/ui/suite/calendar/modules/calendar-more.js");
const HARNESS: &str = r#"
const window = {};
const clicks = {};
const requests = [];
const button = name => ({addEventListener(type, cb) { clicks[name] = cb; }});
const nodes = {
    "mini-cal-days": button("day"), "mini-cal-title": {},
    "next-month": button("next"), "prev-month": button("prev")
};
const document = {
    readyState: "loading",
    addEventListener() {},
    querySelectorAll: () => [],
    querySelector: () => null,
    getElementById: id => nodes[id] || null
};
const gbFormatDate = date => date.getFullYear() + "-" + (date.getMonth() + 1);
const fetch = () => new Promise(resolve => requests.push(resolve));
"#;

#[test]
fn browsing_months_and_loading_only_the_last_selected_date() -> Result<(), String> {
    let runtime = Runtime::new().map_err(|e| e.to_string())?;
    let context = Context::full(&runtime).map_err(|e| e.to_string())?;
    let run = |source: &str| -> Result<(), String> {
        context
            .with(|ctx| ctx.eval::<(), _>(source))
            .map_err(|e| e.to_string())?;
        while runtime.is_job_pending() {
            runtime.execute_pending_job().map_err(|e| e.to_string())?;
        }
        Ok(())
    };
    let value = |source: &str| {
        context
            .with(|ctx| ctx.eval::<String, _>(source))
            .map_err(|e| e.to_string())
    };
    run(HARNESS)?;
    run(CALENDAR)?;
    run(EVENTS)?;
    run("const state = window.__calCS, calendar = window.CalendarModule;
         state.selectedDate = new Date(2027,0,31);
         state.currentDate = new Date(state.selectedDate);
         state.currentView = 'month';
         calendar.refreshElements(); calendar.renderMiniCalendar(); calendar.bindEvents();
         clicks.next()")?;
    let title = "nodes['mini-cal-title'].textContent";
    assert_eq!(value(title)?, "2027-2");
    assert_eq!(value("gbFormatDate(state.currentDate)")?, "2027-1");
    run("calendar.navigate(1)")?;
    assert_eq!(value(title)?, "2027-2");
    assert_eq!(value("String(state.selectedDate.getDate())")?, "28");
    run("const select = date => clicks.day({target:{classList:{contains:()=>true},dataset:{date}}});
         select('2027-3-31'); clicks.prev()")?;
    assert_eq!(value(title)?, "2027-2");
    run("select('2027-2-12'); requests[2]({ok:true, json:()=>['latest']})")?;
    run("requests[1]({ok:false,status:500}); requests[0]({ok:true, json:()=>['old']})")?;
    assert_eq!(value("state.events.join(',')")?, "latest");
    Ok(())
}
