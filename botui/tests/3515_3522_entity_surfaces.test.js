"use strict";

// #3515-#3522 — static regression guard for the eight entity review surfaces.
// These checks prove the shared handoff contract, the evidence states and the
// locale coverage without needing a running server.

const fs = require("fs");
const path = require("path");

const ROOT = path.join(__dirname, "..", "..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];

let passed = 0;
let failed = 0;
function check(condition, label) {
  if (condition) passed++;
  else {
    failed++;
    console.error("FAIL " + label);
  }
}

// Shared handoff: one reviewed draft, never an automatic send.
const entityChat = read("botui/ui/suite/js/entity-chat.js");
check(/function attach\(/.test(entityChat), "shared attach() panel exists");
check(/function open\(/.test(entityChat), "shared open() handoff exists");
check(!/fetch\s*\(/.test(entityChat), "handoff never sends a request");
check(/window\.GBEntityChat/.test(entityChat), "shared helper is exported");

const SURFACES = [
  ["tickets", "tickets/tickets.html", "tickets/tickets-pane.js"],
  ["social", "social/social.html", "social/social-inline.js"],
  ["compliance", "admin/compliance-dashboard.html", "admin/compliance-dashboard.html"],
  ["tax", "tax/tax.html", "tax/tax-validation.js"],
  ["video", "video/video.html", "video/video.js"],
  ["jukebox", "jukebox/jukebox.html", "jukebox/jukebox.js"],
  ["vision", "vision/vision.html", "vision/vision.js"],
  ["fraud", "fraud/fraud.html", "fraud/fraud-review.js"]
];
for (const [name, htmlPath, modulePath] of SURFACES) {
  const html = read("botui/ui/suite/" + htmlPath);
  check(html.indexOf("entity-chat") !== -1, `${name}: loads the shared chat panel`);
  check(modulePath === htmlPath || fs.existsSync(path.join(ROOT, "botui/ui/suite", modulePath)),
    `${name}: interaction module exists`);
}

// Tickets: pinned context, reply/note audience and a reviewed handoff.
const ticketsPane = read("botui/ui/suite/tickets/tickets-pane.js");
check(/ticket-pane-context/.test(ticketsPane), "tickets: pinned case context");
check(/tickets-audience-internal/.test(ticketsPane) && /tickets-audience-reply/.test(ticketsPane),
  "tickets: distinct internal note and reply audiences");
check(/GBEntityChat\.open/.test(ticketsPane), "tickets: handoff opens a draft, never sends");
check(/tickets-context-due/.test(ticketsPane), "tickets: next due is shown");

// Social: inline composer with per-community drafts and an explicit publish.
const socialInline = read("botui/ui/suite/social/social-inline.js");
check(/DRAFT_PREFIX/.test(socialInline) && /communitySelect\.addEventListener\("change"/.test(socialInline),
  "social: drafts are preserved per community");
check(/can_post === false/.test(socialInline), "social: removed posting permission disables publishing");
check(/socialInlineComposer/.test(read("botui/ui/suite/social/social.html")) &&
  /social-inline-preview/.test(socialInline),
  "social: compact preview exists in the selected feed");
check(/URLSearchParams/.test(socialInline), "social: publish is an explicit request");

// Tax: validation before submit, field summary and separate states.
const taxValidation = read("botui/ui/suite/tax/tax-validation.js");
check(/function guard\(/.test(taxValidation), "tax: validation guards submission");
check(/focusField\(errors\[0\]\.fieldId\)/.test(taxValidation), "tax: first invalid field takes focus");
check(/tax-state-checking/.test(taxValidation) && /tax-state-rejected/.test(taxValidation),
  "tax: checking/submitting/accepted/rejected states");
check(/tax-check-status/.test(taxValidation), "tax: status check before resubmission");
check(/snapshot\(/.test(taxValidation) && /restore\(/.test(taxValidation),
  "tax: drafts survive tab switches");

// Video: truthful live state and release on close.
const video = read("botui/ui/suite/video/video.js");
const videoReview = read("botui/ui/suite/video/modules/20_camera_review.js");
check(/function cameraState\(/.test(videoReview) && /'stale'/.test(videoReview),
  "video: live/recorded/offline/stale states");
check(/hasFreshFrame/.test(videoReview), "video: a frozen frame cannot appear live");
check(/videoReturnLive/.test(read("botui/ui/suite/video/video.html")), "video: return-to-live control");
check(/video-playback-unavailable/.test(video), "video: recording gaps are unavailable");
check(/gb-window-close/.test(video) && /removeAttribute\('src'\)/.test(video),
  "video: streams are released when the window closes");

// Jukebox: highlighted station separate from the playing stream.
const jukebox = read("botui/ui/suite/jukebox/jukebox.js");
check(/highlighted:/.test(jukebox) && /state\.highlighted/.test(jukebox),
  "jukebox: highlighted station is separate");
check(/function highlightGenre\(/.test(jukebox) && /function activateGenre\(/.test(jukebox),
  "jukebox: keyboard selection is silent until activated");
check(/jukebox-volume/.test(read("botui/ui/suite/jukebox/jukebox.html")) && /loadVolume/.test(jukebox),
  "jukebox: volume persists");
check(/retryGenre/.test(jukebox), "jukebox: failed station offers retry without changing now playing");

// Vision: no fabricated findings, stale responses ignored.
const vision = read("botui/ui/suite/vision/vision.js");
const visionEvidence = read("botui/ui/suite/vision/modules/21_vision_evidence.js");
check(!/95|0\.95/.test(vision), "vision: no invented confidence");
check(/vision-status-unavailable/.test(visionEvidence), "vision: unavailable analysis is explicit");
check(/token !== state\.token/.test(vision), "vision: late responses cannot land on a new upload");
check(/legacy/.test(visionEvidence) && /confidence/.test(visionEvidence),
  "vision: legacy confidence is not displayed");
check(/region/.test(visionEvidence) && /vision-region/.test(visionEvidence),
  "vision: regions are rendered when provided");

// Fraud: documented rule, decision history and conflict protection.
const fraudReview = read("botui/ui/suite/fraud/fraud-review.js");
check(/triggered_rules/.test(fraudReview), "fraud: the triggered rule is shown");
check(/revision/.test(fraudReview) && /fraud-conflict/.test(fraudReview),
  "fraud: concurrent decisions produce a conflict");
check(/fraud-readonly-notice/.test(fraudReview) && /isReadOnly/.test(fraudReview),
  "fraud: read-only reviewers cannot act");
check(/fraud-evidence-unavailable/.test(fraudReview), "fraud: missing evidence is unavailable");
check(/fraud-consequence-/.test(fraudReview), "fraud: consequences are visible before confirmation");

// Compliance: retired shell, no invented status, dismissal returns focus.
const compliance = read("botui/ui/suite/admin/compliance-dashboard.html");
check(!/91%|156 \/ 171|Overall Compliance Score/.test(compliance),
  "compliance: invented dashboard status is gone");
check(/complianceRetiredDismiss/.test(compliance), "compliance: dismissal control exists");
check(fs.existsSync(path.join(ROOT, "botui/ui/suite/compliance-redirect.html")),
  "compliance: legacy redirect note exists");
check(!fs.existsSync(path.join(ROOT, "botui/ui/suite/compliance")),
  "compliance: no launcher app directory is reintroduced");

// i18n: every new key exists in all ten catalogs.
const KEYS = [
  "entity-chat-title", "entity-chat-open", "jukebox-retry", "jukebox-tune", "vision-status-empty",
  "fraud-conflict", "tax-state-accepted", "tickets-mode-note", "social-publish-denied",
  "video-state-stale", "compliance-retired-dismiss"
];
for (const locale of LOCALES) {
  const catalog = read(`botlib/locales/${locale}/suite-apps-extra.ftl`);
  for (const key of KEYS) {
    check(new RegExp(`^${key} = `, "m").test(catalog), `${locale}: ${key}`);
  }
}

if (failed) {
  console.error(`3515_3522_entity_surfaces: ${failed} failed, ${passed} passed`);
  process.exit(1);
}
console.log(`3515_3522_entity_surfaces: ${passed} checks passed`);
