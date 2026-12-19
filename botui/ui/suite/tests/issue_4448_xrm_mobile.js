#!/usr/bin/env node
// Offline contract checks for #4448. Browser UAT still owns real XRM records,
// keyboard/rotation and software-keyboard geometry.
const fs = require('fs');
const path = require('path');

const repo = path.resolve(__dirname, '../../../..');
const read = (file) => fs.readFileSync(path.join(repo, file), 'utf8');
const css = read('botui/ui/suite/xrm/xrm-crud.css');
const pane = read('botui/ui/suite/xrm/xrm-detail-pane.js');
const records = read('botui/ui/suite/xrm/xrm-records.js');
const detail = read('botserver/crates/botxrm/src/ui/fragments/record_detail.rs');

function assert(condition, message) {
  if (!condition) throw new Error(message);
}

assert(css.includes('grid-template-columns: repeat(auto-fit, minmax(min(100%, 180px), 1fr));'),
  'detail fields fit the owning pane without forcing horizontal overflow');
assert(css.includes('@container xrm (max-width: 560px)'), 'narrow pane query exists');
assert(css.includes('.record-detail-fields { grid-template-columns: minmax(0, 1fr); }'),
  'long labels and values stack in a narrow pane');
assert(css.includes('.activity-form { grid-template-columns: minmax(0, 1fr) auto; align-items: stretch; }'),
  'activity form reflows inside compact panes');
assert(css.includes('@container xrm (max-width: 380px)'), 'phone-width activity query exists');
assert(css.includes('min-height: 44px;'), 'detail/activity controls retain touch targets');
assert(css.includes('overflow-wrap: anywhere;') && css.includes('word-break: break-word;'),
  'long customer values wrap without clipping');
assert(css.includes('overflow-y: auto;') && css.includes('overflow-x: hidden;'),
  'record body is the local scroll owner');

assert(records.includes('detailPane.nextRequest(panel)'), 'record opens invalidate prior requests');
assert(records.includes('panel.dataset.requestKey !== token'), 'stale record response cannot overwrite a newer record');
assert(pane.includes('form.dataset.submitting === \'1\''), 'duplicate activity submits are blocked');
assert(pane.includes('showActivityError(status'), 'activity rejection is surfaced in the same form');
assert(pane.includes('if (submit) submit.disabled = false;'), 'activity action is restored after rejection');
assert(detail.includes('class="activity-form"'), 'detail response includes the activity form');
assert(detail.includes('data-i18n="xrm-activity-log"'), 'activity action is localized');

console.log('issue_4448_xrm_mobile: 15 checks passed');
