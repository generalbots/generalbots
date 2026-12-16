(function (window) {
  "use strict";
  if (typeof window.WindowManager !== "undefined" || window.__GBWindowManager) return;
  var WM = (window.__GBWindowManager = {});
const APPS_REGISTRY = [
  { id: "settings", title: "Settings", category: "system", color: "#64748b", hxGet: "/suite/settings/index.html", icon: '<circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 0 1 0 2.83 2 2 0 0 1-2.83 0l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 0 1-2 2 2 2 0 0 1-2-2v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 0 1-2.83 0 2 2 0 0 1 0-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 0 1 0-4h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 0 1 0-2.83 2 2 0 0 1 2.83 0l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 0 1 2-2 2 2 0 0 1 2 2v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 0 1 2.83 0 2 2 0 0 1 0 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9a1.65 1.65 0 0 0 1.51 1H21a2 2 0 0 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z"/>' },
  { id: "about", title: "About", category: "system", color: "#64748b", hxGet: "/suite/about/about.html", icon: '<circle cx="12" cy="12" r="10"/><line x1="12" y1="16" x2="12" y2="12"/><line x1="12" y1="8" x2="12.01" y2="8"/>' },
  { id: "vibe", title: "Vibe", category: "ai", color: "#84d669", hxGet: "/suite/partials/vibe.html", icon: '<path d="M12 2v20M17 5H9.5a3.5 3.5 0 0 0 0 7h5a3.5 3.5 0 0 1 0 7H6"/>' },
  { id: "xrm", title: "XRM", category: "business", color: "#3b82f6", hxGet: "/suite/xrm/xrm.html", icon: '<path d="M17 21v-2a4 4 0 0 0-4-4H5a4 4 0 0 0-4 4v2"/><circle cx="9" cy="7" r="4"/><path d="M23 21v-2a4 4 0 0 0-3-3.87"/><path d="M16 3.13a4 4 0 0 1 0 7.75"/>' },
  { id: "campaigns", title: "Campaigns", category: "business", color: "#f59e0b", hxGet: "/suite/campaigns/campaigns.html", icon: '<path d="M22 12h-4l-3 9L9 3l-3 9H2"/>' },
  // #3436 — this is the admin event stream (dead letters, replay, publish),
  // not a calendar. Only an administrator launcher lists it.
  { id: "events", title: "Event stream (Admin)", category: "system", color: "#0ea5e9", hxGet: "/suite/events/events.html", admin: true, icon: '<path d="M22 12h-4l-3 9L9 3l-3 9H2"/>' },
  { id: "approvals", title: "Approvals", category: "office", color: "#f59e0b", hxGet: "/suite/approvals/approvals.html", icon: '<path d="M9 11l3 3L22 4"/><path d="M21 12v7a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h11"/>' },
  { id: "analytics", title: "Analytics", category: "business", color: "#0ea5e9", hxGet: "/suite/analytics/analytics.html", icon: '<line x1="18" y1="20" x2="18" y2="10"/><line x1="12" y1="20" x2="12" y2="4"/><line x1="6" y1="20" x2="6" y2="14"/><line x1="2" y1="20" x2="22" y2="20"/>' },
  { id: "attendant", title: "Attendant", category: "business", color: "#22c55e", hxGet: "/suite/attendant/index.html", icon: '<path d="M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z"/><circle cx="9" cy="10" r="1"/><circle cx="12" cy="10" r="1"/><circle cx="15" cy="10" r="1"/>' },
  { id: "lists", title: "Lists", category: "business", color: "#8b5cf6", hxGet: "/suite/lists/lists.html", icon: '<line x1="8" y1="6" x2="21" y2="6"/><line x1="8" y1="12" x2="21" y2="12"/><line x1="8" y1="18" x2="21" y2="18"/><line x1="3" y1="6" x2="3.01" y2="6"/><line x1="3" y1="12" x2="3.01" y2="12"/><line x1="3" y1="18" x2="3.01" y2="18"/>' },
  { id: "tasks", title: "Tasks", category: "office", color: "#22c55e", hxGet: "/suite/tasks/tasks.html", launcher_default: true, icon: '<path d="M9 11l3 3L22 4"/><path d="M21 12v7a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h11"/>' },
  { id: "automations", title: "Automations", category: "system", color: "#8b5cf6", hxGet: "/suite/automations/automations.html", icon: '<path d="M12 2v4"/><path d="M12 18v4"/><path d="M4.93 4.93l2.83 2.83"/><path d="M16.24 16.24l2.83 2.83"/><path d="M2 12h4"/><path d="M18 12h4"/><path d="M4.93 19.07l2.83-2.83"/><path d="M16.24 7.76l2.83-2.83"/><circle cx="12" cy="12" r="3"/>' },
  { id: "chat", title: "Chat", category: "ai", color: "#84d669", hxGet: "/suite/partials/chat.html?v=89", icon: '<path d="M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z"/>' },
  { id: "terminal", title: "Terminal", category: "dev", color: "#64748b", hxGet: "/suite/partials/terminal.html", icon: '<polyline points="4 17 10 11 4 5"/><line x1="12" y1="19" x2="20" y2="19"/>' },
  // #3378 — contextual file viewer only; never a launcher, search or pin.
  { id: "preview", title: "Preview", category: "tools", color: "#0ea5e9", hxGet: "/suite/partials/preview.html", width: 780, height: 640, internal: true, icon: '<path d="M1 12s4-8 11-8 11 8 11 8-4 8-11 8-11-8-11-8z"/><circle cx="12" cy="12" r="3"/>' },
  { id: "memory", title: "Memory", category: "ai", color: "#8b5cf6", hxGet: "/suite/memory/memory.html", icon: '<path d="M12 2a7 7 0 0 0-7 7c0 2 1 3 2 4v3a2 2 0 0 0 2 2h6a2 2 0 0 0 2-2v-3c1-1 2-2 2-4a7 7 0 0 0-7-7z"/><line x1="9" y1="21" x2="15" y2="21"/>' },
  { id: "drive", title: "Explorer", category: "system", color: "#f59e0b", hxGet: "/suite/drive/drive.html", icon: '<path d="M22 19a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h5l2 3h9a2 2 0 0 1 2 2z"/>' },
  { id: "editor", title: "Editor", category: "dev", color: "#3b82f6", hxGet: "/suite/editor.html", icon: '<polyline points="16 18 22 12 16 6"/><polyline points="8 6 2 12 8 18"/>' },
  { id: "designer", title: "Designer", category: "office", color: "#ec4899", hxGet: "/suite/designer.html", icon: '<path d="M12 19l7-7 3 3-7 7-3-3z"/><path d="M18 13l-1.5-7.5L2 2l3.5 14.5L13 18l5-5z"/><path d="M2 2l7.586 7.586"/><circle cx="11" cy="11" r="2"/>' },
  { id: "browser", title: "Browser", category: "system", color: "#3b82f6", hxGet: "/suite/browser/browser.html?v=2", icon: '<circle cx="12" cy="12" r="10"/><polygon points="16.24 7.76 14.12 14.12 7.76 16.24 9.88 9.88 16.24 7.76"/>' },
  { id: "canvas", title: "Canvas", category: "office", color: "#0ea5e9", hxGet: "/suite/canvas/canvas.html", icon: '<rect x="3" y="3" width="18" height="18" rx="2"/><path d="M3 15l5-5 4 4 3-3 6 6"/><circle cx="8" cy="8" r="1.5"/>' },
  { id: "database", title: "Database", category: "dev", color: "#f59e0b", hxGet: "/suite/database/database.html", icon: '<ellipse cx="12" cy="5" rx="9" ry="3"/><path d="M21 12c0 1.66-4 3-9 3s-9-1.34-9-3"/><path d="M3 5v14c0 1.66 4 3 9 3s9-1.34 9-3V5"/>' },
  { id: "desktop", title: "Desktop", category: "system", color: "#06b6d4", hxGet: "/suite/desktop/vdi.html", icon: '<rect x="2" y="3" width="20" height="14" rx="2" ry="2"/><line x1="8" y1="21" x2="16" y2="21"/><line x1="12" y1="17" x2="12" y2="21"/>' },
  { id: "player", title: "Player", category: "system", color: "#8b5cf6", hxGet: "/suite/player/player.html", icon: '<polygon points="5 3 19 12 5 21 5 3"/>' },
  { id: "mail", title: "Mail", category: "office", color: "#3b82f6", hxGet: "/suite/mail/mail.html", icon: '<path d="M4 4h16c1.1 0 2 .9 2 2v12c0 1.1-.9 2-2 2H4c-1.1 0-2-.9-2-2V6c0-1.1.9-2 2-2z"/><polyline points="22,6 12,13 2,6"/>' },
  { id: "meet", title: "Meet", category: "office", color: "#ef4444", hxGet: "/suite/meet/meet.html", icon: '<polygon points="23 7 16 12 23 17 23 7"/><rect x="1" y="5" width="15" height="14" rx="2" ry="2"/>' },
  { id: "docs", title: "Docs", category: "office", color: "#3b82f6", hxGet: "/suite/docs/docs.html", icon: '<path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z"/><polyline points="14 2 14 8 20 8"/><line x1="16" y1="13" x2="8" y2="13"/><line x1="16" y1="17" x2="8" y2="17"/>' },
  { id: "slides", title: "Slides", category: "office", color: "#f97316", hxGet: "/suite/slides/slides.html", icon: '<rect x="2" y="3" width="20" height="14" rx="2"/><line x1="8" y1="21" x2="16" y2="21"/><line x1="12" y1="17" x2="12" y2="21"/><rect x="6" y="7" width="12" height="6" rx="1"/>' },
  { id: "paper", title: "Paper", category: "office", color: "#6366f1", hxGet: "/suite/paper/paper.html", icon: '<path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z"/><polyline points="14 2 14 8 20 8"/><line x1="9" y1="13" x2="15" y2="13"/><line x1="9" y1="17" x2="13" y2="17"/>' },
  { id: "plan", title: "Plan", category: "office", color: "#f59e0b", hxGet: "/suite/plan/plan.html", icon: '<rect x="3" y="3" width="7" height="7"/><rect x="14" y="3" width="7" height="7"/><rect x="14" y="14" width="7" height="7"/><rect x="3" y="14" width="7" height="7"/><line x1="10" y1="6" x2="14" y2="6"/><line x1="6" y1="10" x2="6" y2="14"/><line x1="10" y1="18" x2="14" y2="18"/><line x1="18" y1="10" x2="18" y2="14"/>' },
  { id: "goals", title: "Goals", category: "office", color: "#22c55e", hxGet: "/suite/goals/goals.html", icon: '<path d="M22 12h-4l-3 9L9 3l-3 9H2"/>' },
  { id: "project", title: "Projects", category: "office", color: "#0ea5e9", hxGet: "/suite/project/project.html", icon: '<rect x="3" y="3" width="18" height="18" rx="2" ry="2"/><line x1="3" y1="9" x2="21" y2="9"/><line x1="9" y1="21" x2="9" y2="9"/>' },
  { id: "calendar", title: "Calendar", category: "office", color: "#ec4899", hxGet: "/suite/calendar/calendar.html", icon: '<rect x="3" y="4" width="18" height="18" rx="2" ry="2"/><line x1="16" y1="2" x2="16" y2="6"/><line x1="8" y1="2" x2="8" y2="6"/><line x1="3" y1="10" x2="21" y2="10"/>' },
  { id: "billing", title: "Billing", category: "business", color: "#22c55e", hxGet: "/suite/billing/billing.html", icon: '<rect x="1" y="4" width="22" height="16" rx="2" ry="2"/><line x1="1" y1="10" x2="23" y2="10"/>' },
  { id: "products", title: "Products", category: "business", color: "#84d669", hxGet: "/suite/products/products.html", icon: '<path d="M21 16V8a2 2 0 0 0-1-1.73l-7-4a2 2 0 0 0-2 0l-7 4A2 2 0 0 0 3 8v8a2 2 0 0 0 1 1.73l7 4a2 2 0 0 0 2 0l7-4A2 2 0 0 0 21 16z"/><polyline points="3.27 6.96 12 12.01 20.73 6.96"/><line x1="12" y1="22.08" x2="12" y2="12"/>' },
  { id: "research", title: "Research", category: "ai", color: "#8b5cf6", hxGet: "/suite/research/research.html", icon: '<circle cx="11" cy="11" r="8"/><line x1="21" y1="21" x2="16.65" y2="16.65"/>' },
  { id: "people", title: "People", category: "business", color: "#3b82f6", hxGet: "/suite/people/people.html", icon: '<path d="M17 21v-2a4 4 0 0 0-4-4H5a4 4 0 0 0-4 4v2"/><circle cx="9" cy="7" r="4"/><path d="M23 21v-2a4 4 0 0 0-3-3.87"/><path d="M16 3.13a4 4 0 0 1 0 7.75"/>' },
  { id: "tickets", title: "Tickets", category: "business", color: "#ef4444", hxGet: "/suite/tickets/tickets.html", icon: '<path d="M14.5 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7.5L14.5 2z"/><polyline points="14 2 14 8 20 8"/><line x1="9" y1="15" x2="15" y2="15"/>' },
  { id: "social", title: "Social", category: "business", color: "#ec4899", hxGet: "/suite/social/social.html", icon: '<path d="M21 11.5a8.38 8.38 0 0 1-.9 3.8 8.5 8.5 0 0 1-7.6 4.7 8.38 8.38 0 0 1-3.8-.9L3 21l1.9-5.7a8.38 8.38 0 0 1-.9-3.8 8.5 8.5 0 0 1 4.7-7.6 8.38 8.38 0 0 1 3.8-.9h.5a8.48 8.48 0 0 1 8 8v.5z"/>' },

  { id: "tax", title: "Tax", category: "business", color: "#f59e0b", hxGet: "/suite/tax/tax.html", icon: '<path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z"/><polyline points="14 2 14 8 20 8"/><line x1="16" y1="13" x2="8" y2="13"/><line x1="16" y1="17" x2="8" y2="17"/>' },
  { id: "video", title: "Video AI", category: "ai", color: "#ef4444", hxGet: "/suite/video/video.html", icon: '<path d="M23 7l-7 5 7 5V7z"/><rect x="1" y="5" width="15" height="14" rx="2" ry="2"/>' },
  { id: "jukebox", title: "JukeBox", category: "ai", color: "#f59e0b", hxGet: "/suite/jukebox/jukebox.html", icon: '<path d="M3 12h2l2-7 4 14 4-14 2 7h4"/>' },
  { id: "vision", title: "Vision", category: "ai", color: "#06b6d4", hxGet: "/suite/vision/vision.html", icon: '<path d="M1 12s4-8 11-8 11 8 11 8-4 8-11 8-11-8-11-8z"/><circle cx="12" cy="12" r="3"/>' },
  { id: "fraud", title: "Anti-Fraud", category: "business", color: "#ef4444", hxGet: "/suite/fraud/fraud.html", icon: '<path d="M12 22s8-4 8-10V5l-8-3-8 3v7c0 6 8 10 8 10z"/><line x1="9" y1="12" x2="15" y2="12"/>' },
  { id: "integrations", title: "Integrations", category: "dev", color: "#8b5cf6", hxGet: "/suite/integrations/integrations.html", icon: '<circle cx="18" cy="5" r="3"/><circle cx="6" cy="12" r="3"/><circle cx="18" cy="19" r="3"/><line x1="8.59" y1="13.51" x2="15.42" y2="17.49"/><line x1="15.41" y1="6.51" x2="8.59" y2="10.49"/>' },
  { id: "vault", title: "Vault", category: "business", color: "#14b8a6", hxGet: "/suite/vault/vault.html", icon: '<rect x="3" y="11" width="18" height="11" rx="2"/><path d="M7 11V7a5 5 0 0 1 10 0v4"/>' },
  // #3383 — installing a plugin changes what this server executes, so the
  // manager is an administrator console, not an everyday launcher tile.
  { id: "plugins", title: "Plugins", category: "dev", color: "#8b5cf6", hxGet: "/suite/plugins/plugins.html", admin: true, icon: '<path d="M10 13a5 5 0 0 0 7.54.54l3-3a5 5 0 0 0-7.07-7.07l-1.72 1.71"/><path d="M14 11a5 5 0 0 0-7.54-.54l-3 3a5 5 0 0 0 7.07 7.07l1.71-1.71"/>' },
  { id: "hr", title: "HR", category: "business", color: "#ec4899", hxGet: "/suite/hr/hr.html", icon: '<path d="M17 21v-2a4 4 0 0 0-4-4H5a4 4 0 0 0-4 4v2"/><circle cx="9" cy="7" r="4"/><path d="M23 21v-2a4 4 0 0 0-3-3.87"/><path d="M16 3.13a4 4 0 0 1 0 7.75"/>' },
  { id: "banking", title: "Banking", category: "business", color: "#22c55e", hxGet: "/suite/banking/banking.html", icon: '<line x1="12" y1="1" x2="12" y2="23"/><path d="M17 5H9.5a3.5 3.5 0 0 0 0 7h5a3.5 3.5 0 0 1 0 7H6"/>' },
  { id: "pos", title: "POS", category: "business", color: "#f59e0b", hxGet: "/suite/pos/pos.html", icon: '<circle cx="9" cy="21" r="1"/><circle cx="20" cy="21" r="1"/><path d="M1 1h4l2.68 13.39a2 2 0 0 0 2 1.61h9.72a2 2 0 0 0 2-1.61L23 6H6"/>' },
  { id: "retail", title: "Retail", category: "business", color: "#ec4899", hxGet: "/suite/retail/retail.html", icon: '<path d="M3 9l9-7 9 7v11a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/><polyline points="9 22 9 12 15 12 15 22"/>' },
  { id: "handoff", title: "Handoff", category: "business", color: "#06b6d4", hxGet: "/suite/handoff/handoff.html", icon: '<path d="M17 21v-2a4 4 0 0 0-4-4H5a4 4 0 0 0-4 4v2"/><circle cx="9" cy="7" r="4"/><path d="M23 21v-2a4 4 0 0 0-3-3.87"/><path d="M16 3.13a4 4 0 0 1 0 7.75"/>' },
  { id: "kyc", title: "KYC", category: "business", color: "#64748b", hxGet: "/suite/kyc/kyc.html", icon: '<rect x="3" y="4" width="18" height="16" rx="2"/><circle cx="12" cy="10" r="3"/><path d="M7 20l1-4h8l1 4"/>' },
  // #3424 — one Clock app and widget; `clock-widget` is only an alias.
  { id: "clock", title: "Clock", category: "office", color: "#06b6d4", hxGet: "/suite/clock/clock.html", icon: '<circle cx="12" cy="12" r="10"/><polyline points="12 6 12 12 16 14"/>' },
  { id: "timeclock", title: "Time Clock", category: "office", color: "#f59e0b", hxGet: "/suite/timeclock/timeclock.html", icon: '<circle cx="12" cy="12" r="10"/><polyline points="12 6 12 12 16 14"/>' },
  { id: "o365", title: "o365", category: "office", color: "#3b82f6", hxGet: "/suite/o365/o365.html", icon: '<rect x="2" y="2" width="9" height="9"/><rect x="13" y="2" width="9" height="9"/><rect x="2" y="13" width="9" height="9"/><rect x="13" y="13" width="9" height="9"/>' },
  { id: "learn", title: "Learn", category: "ai", color: "#84d669", hxGet: "/suite/learn/learn-app.html", icon: '<path d="M2 3h6a4 4 0 0 1 4 4v14a3 3 0 0 0-3-3H2z"/><path d="M22 3h-6a4 4 0 0 0-4 4v14a3 3 0 0 1 3-3h7z"/>' },
  // #3377 — Minutes opens from Meet's meeting details and from its deep link;
  // it is no longer a standalone launcher tile.
  { id: "minutes", title: "Minutes", category: "office", color: "#8b5cf6", hxGet: "/suite/minutes/minutes.html", internal: true, icon: '<path d="M12 20h9"/><path d="M16.5 3.5a2.121 2.121 0 0 1 3 3L7 19l-4 1 1-4L16.5 3.5z"/>' },
  { id: "sheet", title: "Sheets", category: "office", color: "#0f9d58", hxGet: "/suite/sheet/sheet.html", icon: '<rect x="3" y="3" width="18" height="18" rx="2"/><line x1="3" y1="9" x2="21" y2="9"/><line x1="9" y1="21" x2="9" y2="9"/>' },
  { id: "calculator", title: "Calculator", category: "system", color: "#0ea5e9", hxGet: "/suite/calculator/calculator.html", icon: '<rect x="5" y="2" width="14" height="20" rx="2"/><line x1="8" y1="6" x2="16" y2="6"/><line x1="8.01" y1="11" x2="8" y2="11"/><line x1="12.01" y1="11" x2="12" y2="11"/><line x1="16.01" y1="11" x2="16" y2="11"/><line x1="8.01" y1="15" x2="8" y2="15"/><line x1="12.01" y1="15" x2="12" y2="15"/><line x1="16.01" y1="15" x2="16" y2="15"/><line x1="8.01" y1="19" x2="8" y2="19"/><line x1="12.01" y1="19" x2="12" y2="19"/><line x1="16.01" y1="19" x2="16" y2="19"/>' },
  { id: "notepad", title: "Notepad", category: "office", color: "#f59e0b", hxGet: "/suite/notepad/notepad.html", icon: '<path d="M11 4H4a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h14a2 2 0 0 0 2-2v-7"/><path d="M18.5 2.5a2.121 2.121 0 0 1 3 3L12 15l-4 1 1-4 9.5-9.5z"/>' },
  { id: "store", title: "App Store", category: "system", color: "#3b82f6", hxGet: "/suite/store/store.html", icon: '<circle cx="12" cy="12" r="10"/><line x1="12" y1="8" x2="12" y2="16"/><line x1="8" y1="12" x2="16" y2="12"/>' },

  { id: "notes", title: "Sticky Notes", category: "office", color: "#f59e0b", hxGet: "/suite/notes/notes.html", icon: '<path d="M4 4h16a1 1 0 0 1 1 1v11a1 1 0 0 1-1 1H9l-5 4V5a1 1 0 0 1 1-1z"/><line x1="8" y1="9" x2="16" y2="9"/><line x1="8" y1="13" x2="13" y2="13"/>' },
  { id: "translation", title: "Translation", category: "office", color: "#0ea5e9", hxGet: "/suite/translation/translation.html", icon: '<path d="M5 8l6 6"/><path d="M4 14h6"/><path d="M2 5h12"/><path d="M7 2h1"/><path d="M22 22l-5-10-5 10"/><path d="M14 18h6"/>' },
  { id: "migration", title: "Migration", category: "system", color: "#64748b", hxGet: "/suite/migration/migration.html", icon: '<path d="M3 7h13l-3-3M21 17H8l3 3"/><path d="M3 7v4h18v4"/>' },
  { id: "photos", title: "Photos", category: "system", color: "#ec4899", hxGet: "/suite/photos/photos.html", icon: '<rect x="3" y="3" width="18" height="18" rx="2"/><circle cx="8.5" cy="8.5" r="1.5"/><path d="M21 15l-5-5L5 21"/>' },
  { id: "timer", title: "Timer", category: "office", color: "#06b6d4", hxGet: "/suite/timer/timer.html", icon: '<circle cx="12" cy="13" r="8"/><path d="M12 9v4l2 2"/><path d="M9 2h6"/>' },
  { id: "weather", title: "Weather", category: "system", color: "#0ea5e9", hxGet: "/suite/weather/weather.html", icon: '<path d="M17.5 19a4.5 4.5 0 1 0-.9-8.9 6 6 0 0 0-11.1 2.4A3.5 3.5 0 0 0 6 19z"/><line x1="12" y1="2" x2="12" y2="4"/><line x1="2" y1="12" x2="4" y2="12"/>' },
  { id: "recycle", title: "Recycle Bin", category: "system", color: "#64748b", hxGet: "/suite/recycle/recycle.html", icon: '<polyline points="3 6 5 6 21 6"/><path d="M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6m3 0V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2"/><line x1="10" y1="11" x2="10" y2="17"/><line x1="14" y1="11" x2="14" y2="17"/>' },
  { id: "workspace", title: "Workspaces", category: "system", color: "#64748b", hxGet: "/suite/workspace/workspace.html", icon: '<rect x="3" y="3" width="7" height="7"/><rect x="14" y="3" width="7" height="7"/><rect x="14" y="14" width="7" height="7"/><rect x="3" y="14" width="7" height="7"/>' },
  { id: "monitoring", title: "Monitoring", category: "system", color: "#ef4444", hxGet: "/suite/monitoring/monitoring.html", icon: '<polyline points="22 12 18 12 15 21 9 3 6 12 2 12"/>' },
];
// Registry ids removed from the product keep working as aliases (#3377,
// #3378, #3424, #3430, #3432). `APP_ALIASES` maps an old id to the surface
// that replaced it; `REMOVED_APPS` lists ids with no replacement, so a deep
// link explains the removal instead of opening a broken window.
var APP_ALIASES = {
  clockapp: "clock",
  "clock-widget": "clock",
  // #3327 — the pre-#3329 CRM id (stored launcher ids and `app://crm` links).
  crm: "xrm",
  sales: "xrm",
  admin: "settings",
  // #3376 — Message Templates live in Campaigns now. Both legacy spellings
  // resolve to that tab, including the `/templates-app` route from old links.
  templates: "campaigns",
  "templates-app": "campaigns",
};
var APP_ALIAS_PARAMS = {
  crm: { view: "pipeline" },
  sales: { view: "quotes" },
  admin: { view: "admin" },
  templates: { tab: "templates" },
  "templates-app": { tab: "templates" },
};
// Old launcher/id → the surface that now owns it (pin migration).
var PIN_ALIASES = {
  "clock-widget": "clock",
  crm: "xrm",
  minutes: "meet",
  templates: "campaigns",
};
var REMOVED_APPS = {
  // #3555/#3542 — a removed app offers its authorized destination next to the
  // dismissible explanation. Concierge's destination is the reviewed goal
  // handoff in Chat, never the retired planner endpoint.
  concierge: { key: "app-removed-concierge", fallback: "Concierge was removed. Ask the assistant in Chat to plan a goal.", destination: { app: "chat", params: {}, titleKey: "app-chat-name", handoff: "goal", actionKey: "chat-plan-goal-open" } },
  compliance: { key: "app-removed-compliance", fallback: "Compliance was removed. Audit data is still available to the server features that use it.", destination: { app: "settings", params: { view: "admin" }, titleKey: "app-settings-name" } },
};

var PREVIEW_KEY = "gb-preview-mode";
var PREVIEW_ALL_KEY = "gb-preview-all";
function readPreviewAllFlag() {
  var fromUrl = false;
  try {
    fromUrl = new URLSearchParams(window.location.search).get("preview") === "all";
  } catch (e) {
    fromUrl = /[?&]preview=all(?:[&#]|$)/.test(window.location.search || "");
  }
  var fromSession = false;
  try { fromSession = sessionStorage.getItem(PREVIEW_ALL_KEY) === "1"; } catch (e) {   }
  return fromUrl || fromSession;
}
var GBPreviewMode = {
  isOn: function () {
    try {
      return localStorage.getItem(PREVIEW_KEY) === "1";
    } catch (e) {
      return false;
    }
  },
  set: function (on) {
    try {
      localStorage.setItem(PREVIEW_KEY, on ? "1" : "0");
    } catch (e) {
    }
    if (!on) {
      WM.previewAll = false;
      try { sessionStorage.removeItem(PREVIEW_ALL_KEY); } catch (e) {   }
    }
    refreshAppsCatalog();
    window.dispatchEvent(new CustomEvent("gb-preview-changed", { detail: { preview: !!on } }));
  },
};
WM.previewAll = readPreviewAllFlag();
if (WM.previewAll) {
  try { sessionStorage.setItem(PREVIEW_ALL_KEY, "1"); } catch (e) {   }
  try { localStorage.setItem(PREVIEW_KEY, "1"); } catch (e) {   }
}
var embeddedApps = APPS_REGISTRY.slice();
var AUTH_GATED_IDS = ["drive", "terminal", "editor", "browser", "integrations", "admin", "migration"];
var anonymousGate = true;
var catalogApps = null;
var catalogLoaded = false;
var productPreviewIds = {};
var productTerminalAvailable = null;
var productAppIds = {};
var CORE_APP_IDS = ["about", "auth", "settings"];
function isCoreAppId(id) {
  return CORE_APP_IDS.indexOf(id) !== -1;
}
/* #3669 — one transport answer for the window manager. The lookup lives in
 * js/app-transport.js (loaded before this file); the window manager never
 * guesses from injected markup whether an app owns its own transport. */
function appTransportOf(appId) {
  if (window.GBAppTransport && typeof window.GBAppTransport.of === "function") {
    return window.GBAppTransport.of(appId);
  }
  return "unknown";
}
function appTransportReason(appId) {
  if (window.GBAppTransport && typeof window.GBAppTransport.reason === "function") {
    return window.GBAppTransport.reason(appId);
  }
  return "Transport registry unavailable.";
}
function isPreviewId(id) {
  if (isCoreAppId(id)) return false;
  if (catalogApps) {
    for (var i = 0; i < catalogApps.length; i++) {
      if (catalogApps[i].id !== id) continue;
      if (catalogApps[i].launcher_visibility === "always") return false;
      if (catalogApps[i].launcher_visibility === "preview") return true;
      // #3377/#3378/#3436 — internal and admin entries are never Preview-mode
      // discoveries, whatever the compatibility list says.
      if (catalogApps[i].launcher_visibility === "internal" ||
          catalogApps[i].launcher_visibility === "admin") return false;
      if (catalogApps[i].preview) return true;
    }
  }
  if (productPreviewIds[id] && !isInternalAppId(id)) return true;
  return false;
}
function embeddedEntry(id) {
  for (var i = 0; i < embeddedApps.length; i++) {
    if (embeddedApps[i].id === id) return embeddedApps[i];
  }
  return null;
}
function isInternalAppId(id) {
  var entry = embeddedEntry(id);
  if (entry && entry.internal === true) return true;
  if (catalogApps) {
    for (var i = 0; i < catalogApps.length; i++) {
      if (catalogApps[i].id === id && catalogApps[i].launcher_visibility === "internal") return true;
    }
  }
  return false;
}
function isAdminAppId(id) {
  var entry = embeddedEntry(id);
  if (entry && entry.admin === true) return true;
  if (catalogApps) {
    for (var i = 0; i < catalogApps.length; i++) {
      if (catalogApps[i].id === id && catalogApps[i].launcher_visibility === "admin") return true;
    }
  }
  return false;
}
/** The server resolves the role for the current bot's organization. */
function canSeeAdminApps() {
  var session = window.__GB_SESSION__;
  if (window.GBSession) {
    return !!(session && session.is_authenticated === true && session.role === "admin");
  }
  return !!(window.GBAuth && typeof window.GBAuth.isAdmin === "function" && window.GBAuth.isAdmin());
}

// #3663 — one policy answer for launcher, deep link, restored window, overflow
// menu, keyboard and contextual actions. The server catalog rule still wins.
function appAccessReason(id) {
  if (window.GBAppPermissions && typeof window.GBAppPermissions.reasonForRegistry === "function") {
    var viaPolicy = window.GBAppPermissions.reasonForRegistry(id, {
      aliases: APP_ALIASES,
      embedded: embeddedApps,
      catalog: catalogApps,
      session: window.__GB_SESSION__,
      localOwner: !!(window.productConfig && window.productConfig.no_security === true),
      callerId: window.WindowManager && window.WindowManager.activeWindowId,
    });
    if (viaPolicy !== null) return viaPolicy;
  }
  var canonical = APP_ALIASES[id] || id;
  if (isAdminAppId(canonical) && !canSeeAdminApps()) return "admin";
  var localOwner = window.productConfig && window.productConfig.no_security === true;
  var signedIn = window.GBSession && typeof window.GBSession.isAuthenticated === "function"
    ? window.GBSession.isAuthenticated() : !anonymousGate;
  if (!localOwner && !signedIn && AUTH_GATED_IDS.indexOf(canonical) !== -1) return "login";
  return "";
}

var lastSessionRole = null;
function revalidateAppAccess() {
  refreshAppsCatalog();
  var wm = window.WindowManager;
  if (!wm || !Array.isArray(wm.openWindows) || typeof wm._closeNow !== "function") return;
  var role = (window.__GB_SESSION__ && window.__GB_SESSION__.role) || "";
  if (window.GBAppPermissions && typeof window.GBAppPermissions.revalidateRegistryAccess === "function") {
    lastSessionRole = window.GBAppPermissions.revalidateRegistryAccess(wm, {
      priorRole: lastSessionRole,
      role: role,
      aliases: APP_ALIASES,
      embedded: embeddedApps,
      catalog: catalogApps,
      session: window.__GB_SESSION__,
      t: window.gbT,
      storage: window.localStorage,
      callerId: wm.activeWindowId,
    });
    return;
  }
  var revoked = false;
  wm.openWindows.slice().forEach(function (record) {
    var denied = !!appAccessReason(record.appId || record.id);
    if (denied === (record.accessPlaceholder === true)) return;
    if (denied) revoked = true;
    var host = document.getElementById("window-" + record.id);
    if (host) {
      host.inert = true;
      host.hidden = true;
    }
    wm._closeNow(record.id, { force: true, immediate: true });
  });
  lastSessionRole = role;
  if (revoked && window.GBToasts && typeof window.GBToasts.show === "function") {
    var t = window.gbT || function (_, fallback) { return fallback; };
    window.GBToasts.show(t("error-permission-denied", "Permission denied"), "", "info");
  }
}
function toRegistryApp(a) {
  if (a.hxGet !== undefined) return a;
  return {
    id: a.id,
    title: a.title,
    category: a.category,
    color: a.color,
    hxGet: a.url,
    description: a.description,
    icon: a.icon,
    launcher_default: a.launcher_default !== false,
    enabled: a.enabled !== false,
    hidden: a.hidden === true,
    internal: a.launcher_visibility === "internal",
    admin: a.launcher_visibility === "admin",
    deep_link_params: a.deep_link_params || null,
    launcher_visibility: a.launcher_visibility || null,
  };
}
function rebuildAppsRegistry() {
  var previewOn = GBPreviewMode.isOn();
  var previewAll = WM.previewAll === true;
  var base = catalogApps && catalogApps.length ? catalogApps : embeddedApps;
  var merged = [];
  var known = {};
  base.forEach(function (a) {
    if (a.compiled === false) return;
    if (!previewAll && a.hidden === true) return;
    if (!previewAll && typeof window.isAppHidden === "function" && window.isAppHidden(a.id)) return;
    var preview = !!a.preview || isPreviewId(a.id);
    var core = isCoreAppId(a.id);
    if (preview && !previewOn && !core && !previewAll) return;
    if (!preview && a.hxGet === undefined && a.enabled === false && !previewAll) return;
    var app = toRegistryApp(a);
    if (previewAll) app.hidden = false;
    app.preview = preview;
    merged.push(app);
    known[app.id] = true;
  });
  embeddedApps.forEach(function (a) {
    if (known[a.id]) return;
    if (!previewAll && typeof window.isAppHidden === "function" && window.isAppHidden(a.id)) return;
    if (catalogLoaded && catalogApps) {
      for (var c = 0; c < catalogApps.length; c++) {
        if (catalogApps[c].id === a.id && catalogApps[c].compiled === false) return;
      }
    }
    var productKnown = !!(window.productConfig && (window.productConfig.apps || window.productConfig.preview_apps));
    if (!previewAll && catalogLoaded && !isCoreAppId(a.id) && String(a.id).indexOf("vibe") !== 0 &&
        !(productKnown ? (productAppIds[a.id] === true || !!productPreviewIds[a.id]) : true)) return;
    var preview = isPreviewId(a.id);
    if (preview && !previewOn && !previewAll) return;
    a.preview = preview;
    merged.push(a);
    known[a.id] = true;
  });
  if (productTerminalAvailable === false) {
    merged = merged.filter(function (app) { return app.id !== "terminal"; });
  }
  merged = merged.filter(function (app) {
    return app.admin !== true || canSeeAdminApps();
  });
  var noSecurityBuild = !!(window.productConfig && window.productConfig.no_security === true);
  var authenticated = false;
  try {
    authenticated = !!(
      window.GBSession && typeof window.GBSession.isAuthenticated === "function"
        ? window.GBSession.isAuthenticated()
        : window.GBSecurity && GBSecurity.isAuthenticated && GBSecurity.isAuthenticated()
    );
  } catch (e) { window.gbLogError ? gbLogError(e, "rebuildAppsRegistry") : console.error("rebuildAppsRegistry", e); }
  if (!authenticated && !noSecurityBuild && !window.GBSession) {
    try {
      if (window.__BOT_IS_PUBLIC__ !== true) {
        var sess = gbStoreGet("gb_chat_default", null);
        if (!sess) {
          try { sess = JSON.parse(sessionStorage.getItem("gb_chat_default") || "null"); } catch (e2) { sess = null; }
        }
        if (sess && (sess.user_id || sess.userId)) authenticated = true;
      }
    } catch (e) { window.gbLogError ? gbLogError(e, "rebuildAppsRegistry") : console.error("rebuildAppsRegistry", e); }
  }
  anonymousGate = !authenticated && !noSecurityBuild;
  if (anonymousGate) merged = merged.filter(function (app) { return AUTH_GATED_IDS.indexOf(app.id) === -1; });
  if (!previewOn) {
    merged = merged.filter(function (app) {
      if (typeof window.isPreviewId === "function" && window.isPreviewId(app.id)) return false;
      return isCoreAppId(app.id) ||
        app.internal === true ||
        app.admin === true ||
        productAppIds[app.id] === true ||
        app.enabled === true;
    });
  }
  window.APPS_REGISTRY = merged;
  if (catalogLoaded) window.__gbAppsCatalogLoaded = true;
  window.dispatchEvent(
    new CustomEvent("gb-apps-catalog-loaded", {
      detail: { apps: merged, preview: previewOn },
    })
  );
}
function refreshAppsCatalog() {
  rebuildAppsRegistry();
}
(function loadProductPreviewList() {
  fetch("/api/product")
    .then(function (r) { return r.ok ? r.json() : null; })
    .then(function (data) {
      if (!data) return;
      if (Array.isArray(data.preview_apps)) {
        productPreviewIds = {};
        data.preview_apps.forEach(function (id) {
          productPreviewIds[String(id)] = true;
        });
      }
      if (Array.isArray(data.apps)) {
        productAppIds = {};
        data.apps.forEach(function (id) {
          productAppIds[String(id)] = true;
        });
      }
      if (typeof data.terminal_available === "boolean") {
        productTerminalAvailable = data.terminal_available;
      }
      rebuildAppsRegistry();
    })
    .catch(function () {   });
})();
(function loadAppsCatalog() {
  fetch("/api/apps/catalog")
    .then(function (r) { if (!r.ok) throw new Error("catalog unavailable"); return r.json(); })
    .then(function (data) {
      if (!data || !Array.isArray(data.apps) || !data.apps.length) return;
      catalogApps = data.apps;
      catalogLoaded = true;
      rebuildAppsRegistry();
    })
    .catch(function () {   });
})();
const CATEGORY_LABELS = {
  ai: "AI & Assistants",
  business: "Business",
  office: "Office & Productivity",
  dev: "Development",
  system: "System & Tools",
};
  // #3741 — split eligibility is measured against each app's compact minimum,
  // not guessed from the viewport breakpoint alone. The fallback covers every
  // app that has no explicit compact footprint yet.
  WM.LAYOUT_LIMITS = {
    divider: 8,
    minPaneWidth: 300,
    minPaneHeight: 360,
    appMinimums: {
      chat: { width: 320, height: 380 },
      docs: { width: 360, height: 380 },
      mail: { width: 360, height: 380 },
      xrm: { width: 360, height: 380 },
      drive: { width: 360, height: 360 },
      sheet: { width: 420, height: 360 },
      settings: { width: 480, height: 420 },
      admin: { width: 480, height: 420 },
    },
  };
  WM.APPS_REGISTRY = APPS_REGISTRY;
  WM.CATEGORY_LABELS = CATEGORY_LABELS;
  WM.GBPreviewMode = GBPreviewMode;
  WM.refreshAppsCatalog = refreshAppsCatalog;
  WM.isCoreAppId = isCoreAppId;
  WM.isPreviewId = isPreviewId;
  WM.isAuthWithheldApp = function (id) { return appAccessReason(id) === "login"; };
  WM.appAccessReason = appAccessReason;
  WM.revalidateAppAccess = revalidateAppAccess;
  // #3377/#3378/#3424/#3430/#3432/#3436 — shared launcher contracts.
  WM.APP_ALIASES = APP_ALIASES;
  WM.APP_ALIAS_PARAMS = APP_ALIAS_PARAMS;
  WM.PIN_ALIASES = PIN_ALIASES;
  WM.REMOVED_APPS = REMOVED_APPS;
  WM.canSeeAdminApps = canSeeAdminApps;
  WM.isInternalAppId = isInternalAppId;
  WM.isAdminAppId = isAdminAppId;
  // #3669 — shared transport contract for window creation and app actions.
  WM.appTransportOf = appTransportOf;
  WM.appTransportReason = appTransportReason;
  window.addEventListener("gb:session:ready", revalidateAppAccess);
  window.addEventListener("gb:session:cleared", revalidateAppAccess);
  document.addEventListener("visibilitychange", function () {
    var session = window.GBSession;
    if (!document.hidden && session && session.isAuthenticated() && typeof session.probe === "function") {
      session.probe(null, true);
    }
  });
})(window);
