"use strict";

/* Offline regression for #4238 — run with `node xrm-provider-timeline.test.js`. */
const assert = require("assert");
const fs = require("fs");
const path = require("path");

const root = path.resolve(__dirname, "../../../../");
const read = (rel) => fs.readFileSync(path.join(__dirname, rel), "utf8");
const timeline = read("xrm-provider-timeline.js");
const panel = read("xrm-provider-panel.js");
const workspace = read("xrm-provider-workspace.js");
const html = read("xrm.html");
const css = read("xrm-crud.css");
const workspaceCss = read("xrm-workspace.css");
const model = require("./xrm-provider-workspace.js");

const checks = [];
function check(name, condition) {
  checks.push(name);
  assert.ok(condition, name);
}

check("xrm.html loads workspace model before timeline", html.indexOf("/suite/xrm/xrm-provider-workspace.js") >= 0 &&
  html.indexOf("/suite/xrm/xrm-provider-workspace.js") < html.indexOf("/suite/xrm/xrm-provider-timeline.js"));
check("timeline script loads panel controller", timeline.includes("xrm-provider-panel.js"));
check("provider workspace mounts into the live XRM app", panel.includes('querySelectorAll(".xrm-container.gb-panes")') &&
  panel.includes('document.addEventListener("htmx:afterSettle", bootPanels)') &&
  panel.includes("nav.parentNode.insertBefore(panel, nav.nextSibling)"));
check("account timeline mounts on record open", timeline.includes('document.addEventListener("xrm:record-opened"'));
check("account timeline checks provider ownership", timeline.includes('fields.commercial_owner !== "provider"'));
check("account timeline handles delegated denial", timeline.includes("response.status === 401 || response.status === 403"));
check("timeline load errors expose an accessible retry action", timeline.includes('retry.dataset.action = "provider-timeline-reload"') &&
  timeline.includes('status.setAttribute("role", "status")') &&
  timeline.includes('reload.closest(".xrm-detail-panel")'));
check("account timeline renders safe text", timeline.includes("textContent = text"));
check("timeline uses owned XRM API", timeline.includes("/api/xrm/provider-timeline") && panel.includes("/api/xrm/provider-timeline"));
check("retry requires audit reason", timeline.includes("reason.length < 4") && panel.includes("reason.length < 4"));
check("retry only for server-granted scope", timeline.includes("data.incomplete_sync && data.can_retry") &&
  panel.includes("data.incomplete_sync && data.can_retry"));
check("provider switcher exists", panel.includes("xrm-provider-switcher") && panel.includes("xrm-provider-select"));
check("customer filter exists", panel.includes("xrm-provider-customer"));
check("honest empty and error states exist", panel.includes("xrm-provider-empty") &&
  panel.includes("xrm-provider-no-access") && panel.includes("xrm-provider-load-error") &&
  panel.includes("xrm-provider-forbidden") && panel.includes("xrm-provider-signin"));
check("unassigned users keep the XRM work area", panel.includes("setPanelVisible(panel, providers.length > 0)") &&
  panel.includes('root.classList.toggle("xrm-has-provider-panel"') &&
  read("xrm-crud.css").includes(".xrm-provider-panel[hidden] { display: none; }") &&
  workspaceCss.includes(".xrm-container.gb-app.xrm-has-provider-panel") &&
  workspaceCss.includes("grid-row: 3;") &&
  workspaceCss.includes(".xrm-container.gb-app > .xrm-provider-panel"));
check("stale panel responses are ignored", panel.includes("generation !== state.generation"));
check("panel uses safe DOM construction", !panel.includes("innerHTML") && !timeline.includes("innerHTML") &&
  !panel.includes("eval(") && !timeline.includes("eval("));

const mapped = model.timelineModel({
  id: "e1",
  kind: "payment_settled",
  occurred_at: "2026-01-02T03:04:05Z",
  amount: 100,
  currency: "USD",
  status: "processed",
  source: "checkout",
  customer_name: "Buyer Co",
  owner: { id: "u1", email: "sales@example.test", label: "sales@example.test" },
  links: {
    quote: "/suite/billing/billing.html?org=a&org_id=seller-a&branch_id=branch-1&document=1&document_kind=quote&view=quotes",
    invoice: "/suite/billing/billing.html?org=a&org_id=seller-a&branch_id=branch-1&document=2&document_kind=invoice&view=invoices",
    service: "/suite/xrm/xrm.html?org=a&org_id=seller-a&branch_id=branch-1&view=accounts"
  }
});
check("timeline model maps owner and status", mapped.ownerEmail === "sales@example.test" && mapped.status === "processed");
check("timeline model maps customer and source", mapped.customerName === "Buyer Co" && mapped.source === "checkout");
check("timeline renderer exposes offer revision and source", timeline.includes("entry.offerRevision") &&
  timeline.includes("xrm-provider-offer-revision") && timeline.includes("xrm-provider-event-source"));
check("timeline model maps deep links", mapped.quoteUrl.endsWith("document_kind=quote&view=quotes") &&
  mapped.invoiceUrl.endsWith("document_kind=invoice&view=invoices") && mapped.serviceUrl.endsWith("view=accounts"));
check("denied links are absent from safe rendering", timeline.includes('href.charAt(0) !== "/"') &&
  timeline.includes("safeLink"));

check("css uses identity tokens and 44px targets", css.includes("var(--id-") && css.includes("min-height: 44px"));

const locales = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
const requiredKeys = [
  "xrm-provider-timeline-title", "xrm-provider-switcher-label", "xrm-provider-customer-label",
  "xrm-provider-all-customers", "xrm-provider-refresh", "xrm-provider-loading",
  "xrm-provider-no-access", "xrm-provider-signin", "xrm-provider-forbidden",
  "xrm-provider-access-denied", "xrm-provider-load-error", "xrm-provider-empty",
  "xrm-provider-counts-label", "xrm-provider-count-total", "xrm-provider-count-signup",
  "xrm-provider-count-quote", "xrm-provider-count-invoice", "xrm-provider-count-renewal",
  "xrm-provider-count-refund", "xrm-provider-owner-label", "xrm-provider-unassigned",
  "xrm-provider-offer-revision", "xrm-provider-event-source",
  "xrm-provider-review-title", "xrm-provider-retry", "xrm-provider-retry-reason-label",
  "xrm-provider-retry-reason-required", "xrm-provider-retry-sent", "xrm-provider-retry-failed",
  "xrm-provider-audit-reason-placeholder", "xrm-provider-open-quote", "xrm-provider-open-invoice",
  "xrm-provider-view-service", "xrm-provider-incomplete", "xrm-provider-status-pending",
  "xrm-provider-status-failed", "xrm-provider-status-review", "xrm-provider-status-processed",
  "xrm-event-unknown", "xrm-event-signup", "xrm-event-quote-requested", "xrm-event-quote-accepted",
  "xrm-event-quote-declined", "xrm-event-order-created", "xrm-event-payment-settled",
  "xrm-event-payment-failed", "xrm-event-renewal-charged", "xrm-event-refunded",
  "xrm-event-order-cancelled", "xrm-event-provisioning-started", "xrm-event-provisioning-failed",
  "xrm-event-subscription-ended"
];
locales.forEach((locale) => {
  const catalog = fs.readFileSync(path.join(root, "botlib/locales", locale, "ui-xrm-workspace.ftl"), "utf8");
  requiredKeys.forEach((key) => {
    assert.ok(new RegExp("^" + key + " = .+$", "m").test(catalog), locale + " missing " + key);
  });
});
checks.push("all ten locale catalogs contain new timeline keys");


// Exercise the real renderer with the server's Suite URL contract.
function node(tag) {
  return {
    tag, childNodes: [],
    appendChild(child) { this.childNodes.push(child); return child; },
    removeChild(child) { this.childNodes.splice(this.childNodes.indexOf(child), 1); },
    get firstChild() { return this.childNodes[0] || null; }
  };
}
const browser = { GBProviderWorkspace: model, __xrmProviderPanelScript: true };
require("vm").runInNewContext(timeline, {
  window: browser, document: { addEventListener() {}, createElement: node }, URLSearchParams
});
const revokedSection = node("section");
revokedSection.appendChild(node("ol")).appendChild(node("li"));
revokedSection.appendChild(node("a"));
browser.GBXrmTimelineUi.showAccessDenied(revokedSection, 403);
check("revocation clears previously rendered timeline and links", revokedSection.childNodes.length === 2 &&
  revokedSection.childNodes.every(child => child.tag !== "ol" && child.tag !== "a") &&
  revokedSection.childNodes[1].textContent.includes("do not have access"));
const expiredSection = node("section");
expiredSection.appendChild(node("li"));
browser.GBXrmTimelineUi.showAccessDenied(expiredSection, 401);
check("expired session clears content and shows sign-in state", expiredSection.childNodes.length === 2 &&
  expiredSection.childNodes[1].textContent.includes("Sign in"));

function render(links) {
  const list = node("ol");
  browser.GBXrmTimelineUi.renderEntries(list, [{
    kind: "payment_settled", offer_revision: "<r7>", source: "checkout", links
  }], "", "", {provider_org_id: "seller-a", operating_branch_id: "branch-1"});
  return list.childNodes[0].childNodes;
}
const billing = "/suite/billing/billing.html?org=a&org_id=seller-a&branch_id=branch-1";
const quoteUrl = billing + "&document=1&document_kind=quote&view=quotes";
const invoiceUrl = billing + "&document=2&document_kind=invoice&view=invoices";
const service = "/suite/xrm/xrm.html?org=a&org_id=seller-a&branch_id=branch-1&view=accounts";
const allowed = render({quote: quoteUrl, invoice: invoiceUrl, service});
check("revision and source render as text", allowed.some(n => n.textContent === "Offer revision: <r7>") &&
  allowed.some(n => n.textContent === "Source: checkout"));
assert.deepStrictEqual(allowed.find(n => n.tag === "div").childNodes.map(n => n.href),
  [quoteUrl, invoiceUrl, service]);
checks.push("three seller-scoped Suite targets");
for (const quote of [null, "/\\example.invalid", invoiceUrl,
  quoteUrl.replace("org_id=seller-a", "org_id=seller-b"),
  quoteUrl.replace("branch-1", "branch-2"),
  quoteUrl + "&branch_id=branch-2",
  quoteUrl + "&document=2",
  quoteUrl.replace("document_kind=quote", "document_kind=invoice"),
  billing + "&document=1"]) {
  check("omit invalid or mismatched link", !render({quote}).some(n => n.tag === "div"));
}
check("service link requires matching seller org", !render({service: service.replace("org_id=seller-a", "org_id=seller-b")})
  .some(n => n.tag === "div") && !render({service: "/suite/xrm/xrm.html?org=a&org_id=seller-a&view=accounts"})
  .some(n => n.tag === "div"));
check("account scope comes from the server", timeline.includes('"/saas-activity"') &&
  !timeline.includes("fields.provider_org_id") && !timeline.includes("fields.customer_org_id"));
check("denied detail revalidates the containing overview",
  timeline.includes('new CustomEvent("xrm:provider-access-denied", { bubbles: true })') &&
  /root\.addEventListener\("xrm:provider-access-denied"[\s\S]*?loadPanel\(root, panel, "", ""\)/.test(panel));
console.log("PASS " + checks.length + " checks");
