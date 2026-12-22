//! Bulk actions must never apply to rows removed by a list swap.

use rquickjs::{Context, Runtime};

const VIEW: &str = include_str!("../../../../../botui/ui/suite/mail/modules/12b_mail_view.js");
const HARNESS: &str = r##"
let checked = ["one", "two"];
const counts = [];
const document = {
    addEventListener() {},
    getElementById: () => null,
    querySelector: () => null,
    querySelectorAll: selector => selector === "#mail-list .mail-item-checkbox:checked"
        ? checked.map(id => ({dataset:{id}})) : []
};
const window = {
    selectedEmails: new Set(checked),
    updateBulkActions() { counts.push(this.selectedEmails.size); }
};
"##;

#[test]
fn keep_checked_conversations_only_until_their_list_is_replaced() -> Result<(), rquickjs::Error> {
    let runtime = Runtime::new()?;
    let context = Context::full(&runtime)?;
    let result = context.with(|ctx| {
        ctx.eval::<(), _>(HARNESS)?;
        ctx.eval::<(), _>(VIEW)?;
        ctx.eval::<String, _>(
            "const swap = window.GBMailView.afterListSwap;
             swap();
             checked = ['two']; swap();
             const remaining = Array.from(window.selectedEmails).join(',');
             checked = []; swap();
             remaining + '|' + counts.join(',') + '|' + window.selectedEmails.size",
        )
    })?;
    assert_eq!(result, "two|2,1,0|0");
    Ok(())
}
