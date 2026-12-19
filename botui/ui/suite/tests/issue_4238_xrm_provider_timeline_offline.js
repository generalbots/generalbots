#!/usr/bin/env node
// Offline wiring and safety contracts for the XRM commercial timeline (#4238).
const fs = require('fs');
const path = require('path');
const repo = path.resolve(__dirname, '../../../..');
const read = (file) => fs.readFileSync(path.join(repo, file), 'utf8');
const html = read('botui/ui/suite/xrm/xrm.html');
const ui = read('botui/ui/suite/xrm/xrm-provider-timeline.js');
const css = read('botui/ui/suite/xrm/xrm-crud.css');
const account = read('botserver/crates/botcloud/src/integration/commercial_projection.rs');
function assert(condition, message) { if (!condition) throw new Error(message); }

assert(html.includes('/suite/xrm/xrm-provider-workspace.js'), 'provider timeline model is loaded');
assert(html.includes('/suite/xrm/xrm-provider-timeline.js'), 'XRM account timeline is mounted');
assert(html.indexOf('/suite/xrm/xrm-provider-workspace.js') < html.indexOf('/suite/xrm/xrm-provider-timeline.js'),
  'timeline module loads after its model');
assert(ui.includes('document.addEventListener("xrm:record-opened"'), 'timeline is tied to account detail open');
assert(ui.includes('fields.commercial_owner !== "provider"'), 'ordinary customer accounts do not query seller timeline');
assert(ui.includes('headers(false)'), 'timeline requests carry authenticated request headers');
assert(ui.includes('response.status === 401 || response.status === 403'), 'delegated denial does not expose data');
assert(ui.includes('data.incomplete_sync && data.can_retry'), 'retry is only exposed when server grant allows it');
assert(ui.includes('reason.length < 4'), 'retry requires an audit reason');
assert(ui.includes('textContent = text'), 'event values are rendered as text, not HTML');
assert(account.includes('"provider_org_id": event.provider_org_id.to_string()') &&
  account.includes('"customer_org_id": event.customer_org_id.to_string()'),
  'projected account carries the ids used to address the protected timeline');
assert(css.includes('.saas-activity') && css.includes('min-height: 44px'), 'timeline actions retain accessible touch targets');
console.log('issue_4238_xrm_provider_timeline_offline: 11 checks passed');
