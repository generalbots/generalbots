//! Generic desktop "edit" clicks must not open the approval revision editor.

use rquickjs::{Context, Runtime};

const EVENTS: &str = include_str!("../../../../../botui/ui/suite/approvals/modules/04_events.js");
const REVIEW: &str = include_str!("../../../../../botui/ui/suite/approvals/modules/07_review.js");
const HARNESS: &str = r#"
function host() {
    return {
        dataset: {}, handlers: [],
        addEventListener(event, cb) { if (event === "click") this.handlers.push(cb); },
        click() { this.handlers.forEach(cb => cb({target: button})); }
    };
}
const button = {
    closest: selector => selector === "[data-action]" ? button : null,
    getAttribute: name => name === "data-action" ? "edit" : ""
};
const root = host(), document = host();
document.getElementById = () => null;
document.querySelector = selector => selector === '[data-gb-app="approvals"]' ? root : null;
let opens = 0;
const window = {addEventListener() {}, GBApprovals: {edit: {open() { opens++; }}}};
"#;
const CHECK: &str = r#"
window.GBApprovals.events.bind();
window.GBApprovals.events.bind();
document.click();
const outside = opens;
root.click();
document.click();
[outside, opens, root.handlers.length, document.handlers.length].join(",");
"#;

#[test]
fn approval_actions_only_handle_clicks_in_their_own_window() -> Result<(), rquickjs::Error> {
    let runtime = Runtime::new()?;
    let context = Context::full(&runtime)?;
    let result = context.with(|ctx| {
        ctx.eval::<(), _>(HARNESS)?;
        ctx.eval::<(), _>(EVENTS)?;
        ctx.eval::<(), _>(REVIEW)?;
        ctx.eval::<String, _>(CHECK)
    })?;
    assert_eq!(result, "0,1,2,0");
    Ok(())
}
