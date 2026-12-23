#!/usr/bin/env node
"use strict";
/*
 * #4620 — prepared Mail follow-ups open destination apps in-app with review
 * UI and memory handoff, never a raw target=_blank URL; Tasks, Calendar, Meet
 * and Drive consume the handoff and keep cancel side-effect free.
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");

const backend = read("botserver/crates/botemail/src/thread_followup.rs").split("#[cfg(test)]")[0];
assert.ok(!backend.includes('target="_blank"'), "preview must not open a raw new tab");
assert.match(backend, /data-mail-followup-open/);
assert.match(backend, /data-followup-app=/);
assert.match(backend, /data-followup-thread=/);
assert.match(backend, /data-followup-attachments=/);
assert.match(backend, /mail-followup-prefill/);
assert.match(backend, /mail-followup-destination-\{action_key\}/);
assert.match(backend, /mail-followup-permission-\{action_key\}/);
assert.match(backend, /pub thread_id: Uuid/);

const bridge = read("botui/ui/suite/js/mail-followup-handoff.js");
assert.match(bridge, /window\.WindowManager\.openDeepLink\(app, \{\}, \{\}\)/);
assert.match(bridge, /document\.dispatchEvent\(new CustomEvent\("gb:mail-followup"/);
assert.match(bridge, /function reviewBanner/);
assert.match(bridge, /function consume\(app\)/);
assert.ok(!bridge.includes('.split("{" + name + "}").split("{" + name + "}")'), "bridge template replacement is single-pass");
assert.match(bridge, /function onReady\(app, handler\)/);

const mail = read("botui/ui/suite/mail/modules/09_thread_context.js");
assert.match(mail, /data-mail-followup-open/);
assert.match(mail, /openFollowupDestination/);
assert.match(mail, /window\.GBMailFollowup\.open\(app, payload\)/);
assert.ok(!mail.includes('target="_blank"'));
for (const rel of [
  "botui/ui/suite/mail/mail.html","botui/ui/suite/tasks/tasks.html",
  "botui/ui/suite/calendar/calendar.html","botui/ui/suite/meet/meet.html","botui/ui/suite/drive/drive.html"
]) {
  assert.match(read(rel), /mail-followup-handoff\.js/, `${rel} includes handoff bridge`);
}
const tasks = read("botui/ui/suite/tasks/tasks-assignees.js");
assert.match(tasks, /GBMailFollowup\.onReady\("tasks"/);
assert.match(tasks, /attachReview\(form, payload, "task"\)/);
assert.match(tasks, /payload\.description = window\.GBMailFollowup\.contextDescription/);
const cal = read("botui/ui/suite/calendar/modules/calendar-more.js");
assert.match(cal, /GBMailFollowup\.onReady\("calendar"/);
assert.match(cal, /attachReview\(form, payload, "calendar"\)/);
assert.match(cal, /__gbCalendarApplyMailFollowup/);
const meet = read("botui/ui/suite/meet/modules/74_init.js");
assert.match(meet, /GBMailFollowup\.onReady\("meet"/);
assert.match(meet, /showModal\("create-modal"\)/);
assert.match(meet, /attachReview\(form, payload, "meet"\)/);
const drive = read("botui/ui/suite/drive/modules/99_init.js");
assert.match(drive, /GBMailFollowup\.onReady\("drive"/);
const driveMail = read("botui/ui/suite/drive/modules/97_mail_followup.js");
assert.match(driveMail, /showMailFollowupReview/);
assert.match(driveMail, /confirmDriveMailCopy/);
assert.match(driveMail, /mail-followup-confirm-copy/);
const driveLoader = read("botui/ui/suite/drive/drive-module-loader.js");
assert.match(driveLoader, /97_mail_followup\.js/);
for (const loc of ["en","pt-BR","es","fr","de","it","ja","ko","ru","zh-CN"]) {
  const ftl = read(`botlib/locales/${loc}/email.ftl`);
  for (const key of ["mail-followup-review","mail-followup-prefill","mail-followup-thread","mail-followup-confirm-copy","mail-followup-destination-task","mail-followup-permission-task","mail-followup-prefill-task","mail-followup-destination-drive"]) {
    assert.match(ftl, new RegExp(`^${key}\\s*=`, "m"), `${loc}: ${key}`);
  }
}
console.log("issue 4620 mail follow-up in-app handoff: PASS");
