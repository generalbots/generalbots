use super::*;

/// Catalog entries 1-34 of the application catalog.
pub(super) fn entries() -> Vec<AppDefinition> {
    vec![
        // #3424 — Clock and its widget are one surface, id `clock`
        // (entries_extra.rs). The duplicate `clock-widget` tile and
        // `/suite/widgets/clock.html` are gone; stored widget layouts migrate
        // to `clock` in the client (widget-registry.js).
        // #2503 / #2501 — approval routing ships as a preview app: no
        // `.product*` profile lists it in `apps=`.
        // #3436 — the "Events" tile was never a calendar: it is the admin
        // event-stream console (dead letters, replay, publish). It keeps its
        // id and route but only an administrator launcher lists it, with a
        // truthful title.
        app_admin(AppSpec {
            id: "events",
            title: "Event stream (Admin)",
            category: "system",
            color: "#0ea5e9",
            url: "/suite/events/events.html",
            description: "Admin event stream: dead-letter queue, replay results and event publishing.",
            keywords: "events dead letters replay stream admin",
            icon: "<path d=\"M22 12h-4l-3 9L9 3l-3 9H2\"/>",
        }),
        app(AppSpec {
            id: "approvals",
            title: "Approvals",
            category: "office",
            color: "#f59e0b",
            url: "/suite/approvals/approvals.html",
            description: "Approval routing, SLA, delegation and e-signature records.",
            keywords: "approval routing sla delegation signature",
            icon: "<path d=\"M9 11l3 3L22 4\"/><path d=\"M21 12v7a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-7\"/>",
        }),
        app_always(AppSpec {
            id: "chat",
            title: "Chat",
            category: "ai",
            color: "#84d669",
            url: "/suite/partials/chat.html?v=3",
            description: "Conversational AI assistant with suggestions, tools and memory.",
            keywords: "conversation assistant ai bot",
            icon: "<path d=\"M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z\"/>",
        }),
        // #1386c — the launcher is Vibe-first: Vibe is the only static app
        // pinned by default. Database, Terminal, Browser, Editor, Canvas etc.
        // are native panes REUSED INSIDE the Vibe window (toolwindows on its
        // toolbar), not desktop applications of their own; dynamic tiles
        // (prod bots `bot-*`, published apps `vibeapp-*`) are appended by the
        // catalog and always surface.
        // #2479 — Vibe declares no requirement on purpose: only its VM-backed
        // project kinds need Incus, and botvibe already answers
        // "vm-skip: incus binary unavailable" for those. The workbench itself
        // (chat, files, deploy) loads on the laptop image, so requiring Incus
        // would hide the appliance's primary app for no gain.
        with_launcher_default(app(AppSpec {
            id: "vibe",
            title: "Vibe",
            category: "ai",
            color: "#84d669",
            url: "/suite/partials/vibe.html",
            description: "Generative agentic workspace for building and running assistants.",
            keywords: "agent generator prompt ai",
            icon: "<path d=\"M12 2v20M17 5H9.5a3.5 3.5 0 0 0 0 7h5a3.5 3.5 0 0 1 0 7H6\"/>",
        })),
        // #1429 — there is ONE Vibe app. Its sub-surfaces (Knowledge Graph,
        // Metrics, Members, Deploy, Database, Metering) are toolwindow views
        // on Vibe's own toolbar (botui/ui/suite/vibe/vibe-windows.js), not
        // standalone catalog ids; no `vibe-*` AppDefinition ships here.
        app(AppSpec {
            id: "research",
            title: "Research",
            category: "ai",
            color: "#8b5cf6",
            url: "/suite/research/research.html",
            description: "AI-powered search and discovery across web, docs and knowledge bases.",
            keywords: "search discovery knowledge ai",
            icon: "<circle cx=\"11\" cy=\"11\" r=\"8\"/><line x1=\"21\" y1=\"21\" x2=\"16.65\" y2=\"16.65\"/>",
        }),
        app(AppSpec {
            id: "automations",
            title: "Automations",
            category: "ai",
            color: "#f97316",
            url: "/suite/automations/automations.html",
            description: "Natural-language scheduled agents with live run dashboard and email/SMS delivery.",
            keywords: "automation schedule cron agent tasks",
            icon: "<path d=\"M12 8v4l3 3\"/><circle cx=\"12\" cy=\"12\" r=\"10\"/>",
        }),
        app(AppSpec {
            id: "memory",
            title: "Memory",
            category: "system",
            color: "#06b6d4",
            url: "/suite/memory/memory.html",
            description: "View, edit and export the personal memory profile your assistant learns from.",
            keywords: "memory recall profile preferences ai",
            icon: "<path d=\"M9.5 2A5.5 5.5 0 0 0 4 7.5c0 1.4.5 2.7 1.4 3.7A5.5 5.5 0 0 0 12 22a5.5 5.5 0 0 0 6.6-10.8A5.5 5.5 0 1 0 9.5 2z\"/>",
        }),
        app(AppSpec {
            id: "video",
            title: "Video AI",
            category: "ai",
            color: "#ef4444",
            url: "/suite/video/video.html",
            description: "AI video editing, analytics and generation.",
            keywords: "video editing ai media",
            icon: "<path d=\"M23 7l-7 5 7 5V7z\"/><rect x=\"1\" y=\"5\" width=\"15\" height=\"14\" rx=\"2\" ry=\"2\"/>",
        }),
        app_always(AppSpec {
            id: "jukebox",
            title: "JukeBox",
            category: "ai",
            color: "#f59e0b",
            url: "/suite/jukebox/jukebox.html",
            description: "Create complete songs, instrumentals and vocal variations with ACE-Step.",
            keywords: "music song lyrics audio generation acestep",
            icon: "<path d=\"M3 12h2l2-7 4 14 4-14 2 7h4\"/>",
        }),
        app(AppSpec {
            id: "vision",
            title: "Vision",
            category: "ai",
            color: "#06b6d4",
            url: "/suite/vision/vision.html",
            description: "Computer vision: image analysis, QR codes and video description.",
            keywords: "vision image qr computer",
            icon: "<path d=\"M1 12s4-8 11-8 11 8 11 8-4 8-11 8-11-8-11-8z\"/><circle cx=\"12\" cy=\"12\" r=\"3\"/>",
        }),
        app(AppSpec {
            id: "learn",
            title: "Learn",
            category: "ai",
            color: "#84d669",
            url: "/suite/learn/learn-app.html",
            description: "Personalized learning platform with courses and assessments.",
            keywords: "learning courses education",
            icon: "<path d=\"M2 3h6a4 4 0 0 1 4 4v14a3 3 0 0 0-3-3H2z\"/><path d=\"M22 3h-6a4 4 0 0 0-4 4v14a3 3 0 0 1 3-3h7z\"/>",
        }),
        // #2479 — the client needs a mail server; the laptop image installs no
        // Stalwart, so this is only offered where one is provisioned.
        requiring(app_always(AppSpec {
            id: "mail",
            title: "Mail",
            category: "office",
            color: "#3b82f6",
            url: "/suite/mail/mail.html",
            description: "Unified email client with AI replies, rules and signatures.",
            keywords: "email inbox message",
            icon: "<path d=\"M4 4h16c1.1 0 2 .9 2 2v12c0 1.1-.9 2-2 2H4c-1.1 0-2-.9-2-2V6c0-1.1.9-2 2-2z\"/><polyline points=\"22,6 12,13 2,6\"/>",
        }), AppRequirement::MAIL),
        app_always(AppSpec {
            id: "calendar",
            title: "Calendar",
            category: "office",
            color: "#ec4899",
            url: "/suite/calendar/calendar.html",
            description: "Calendar and scheduling with conflict detection and invites.",
            keywords: "schedule events appointments",
            icon: "<rect x=\"3\" y=\"4\" width=\"18\" height=\"18\" rx=\"2\" ry=\"2\"/><line x1=\"16\" y1=\"2\" x2=\"16\" y2=\"6\"/><line x1=\"8\" y1=\"2\" x2=\"8\" y2=\"6\"/><line x1=\"3\" y1=\"10\" x2=\"21\" y2=\"10\"/>",
        }),
        // #2479 — video needs LiveKit; the laptop image installs no meeting
        // server, so the pane would open empty on the appliance.
        requiring(app(AppSpec {
            id: "meet",
            title: "Meet",
            category: "office",
            color: "#ef4444",
            url: "/suite/meet/meet.html",
            description: "Video meetings with screen sharing and collaborative whiteboards.",
            keywords: "video call meeting conference",
            icon: "<polygon points=\"23 7 16 12 23 17 23 7\"/><rect x=\"1\" y=\"5\" width=\"15\" height=\"14\" rx=\"2\" ry=\"2\"/>",
        }), AppRequirement::MEET),
        app_always(AppSpec {
            id: "docs",
            title: "Docs",
            category: "office",
            color: "#3b82f6",
            url: "/suite/docs/docs.html",
            description: "Collaborative document editor with AI assistance.",
            keywords: "document editor write",
            icon: "<path d=\"M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z\"/><polyline points=\"14 2 14 8 20 8\"/><line x1=\"16\" y1=\"13\" x2=\"8\" y2=\"13\"/><line x1=\"16\" y1=\"17\" x2=\"8\" y2=\"17\"/>",
        }),
        app_always(AppSpec {
            id: "sheet",
            title: "Sheets",
            category: "office",
            color: "#0f9d58",
            url: "/suite/sheet/sheet.html",
            description: "Spreadsheets with formulas, charts, filtering, sorting, merge, freeze panes, validation and CSV/XLSX import/export. When the user asks for a chart, create it with sheet.chart.create — never ask the user to insert one by hand.",
            keywords: "spreadsheet table grid formula chart filter sort merge freeze validation",
            icon: "<rect x=\"3\" y=\"3\" width=\"18\" height=\"18\" rx=\"2\"/><line x1=\"3\" y1=\"9\" x2=\"21\" y2=\"9\"/><line x1=\"9\" y1=\"21\" x2=\"9\" y2=\"9\"/>",
        }),
        app_always(AppSpec {
            id: "slides",
            title: "Slides",
            category: "office",
            color: "#f59e0b",
            url: "/suite/slides/slides.html",
            description: "Presentation builder with themes and collaboration.",
            keywords: "presentation slides deck",
            icon: "<rect x=\"3\" y=\"3\" width=\"18\" height=\"18\" rx=\"2\"/><path d=\"M8 3v18M16 3v18\"/>",
        }),
        app_always(AppSpec {
            id: "paper",
            title: "Paper",
            category: "office",
            color: "#8b5cf6",
            url: "/suite/paper/paper.html",
            description: "Rich notes and documents with AI writing assistance.",
            keywords: "notes writing ai document",
            icon: "<path d=\"M12 20h9\"/><path d=\"M16.5 3.5a2.121 2.121 0 0 1 3 3L7 19l-4 1 1-4L16.5 3.5z\"/>",
        }),
        // #1505 — Tasks hosts the AutoTask items list; it is a primary
        // surface, so it must appear in every launcher by default (the
        // default `launcher_default: false` hid it from start menu and rail).
        with_launcher_default(app_always(AppSpec {
            id: "tasks",
            title: "Tasks",
            category: "office",
            color: "#22c55e",
            url: "/suite/tasks/tasks.html",
            description: "Task management with AI autotask execution.",
            keywords: "todo tasks project",
            icon: "<path d=\"M9 11l3 3L22 4\"/><path d=\"M21 12v7a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h11\"/>",
        })),
        app(AppSpec {
            id: "plan",
            title: "Plan",
            category: "office",
            color: "#f59e0b",
            url: "/suite/plan/plan.html",
            description: "Strategic planning with OKRs and roadmap boards.",
            keywords: "planning roadmap okr",
            icon: "<rect x=\"3\" y=\"3\" width=\"7\" height=\"7\"/><rect x=\"14\" y=\"3\" width=\"7\" height=\"7\"/><rect x=\"14\" y=\"14\" width=\"7\" height=\"7\"/><rect x=\"3\" y=\"14\" width=\"7\" height=\"7\"/><line x1=\"10\" y1=\"6\" x2=\"14\" y2=\"6\"/><line x1=\"6\" y1=\"10\" x2=\"6\" y2=\"14\"/><line x1=\"10\" y1=\"18\" x2=\"14\" y2=\"18\"/><line x1=\"18\" y1=\"10\" x2=\"18\" y2=\"14\"/>",
        }),
        app(AppSpec {
            id: "goals",
            title: "Goals",
            category: "office",
            color: "#22c55e",
            url: "/suite/goals/goals.html",
            description: "Objective and key results tracking with AI suggestions.",
            keywords: "okr goals objectives",
            icon: "<path d=\"M22 12h-4l-3 9L9 3l-3 9H2\"/>",
        }),
        // #3377 — Minutes is embedded in Meet's meeting details. The id and
        // route stay (the minutes deep link must still open), but it is no
        // longer a standalone launcher tile; pins migrate to Meet.
        app_internal(AppSpec {
            id: "minutes",
            title: "Minutes",
            category: "office",
            color: "#8b5cf6",
            url: "/suite/minutes/minutes.html",
            description: "Meeting minutes, attendees, decisions, actions and signatures, bound to a meeting.",
            keywords: "meeting minutes summary transcript decisions actions signatures",
            icon: "<path d=\"M12 20h9\"/><path d=\"M16.5 3.5a2.121 2.121 0 0 1 3 3L7 19l-4 1 1-4L16.5 3.5z\"/>",
        }),
        app(AppSpec {
            id: "timeclock",
            title: "Time Clock",
            category: "office",
            color: "#f59e0b",
            url: "/suite/timeclock/timeclock.html",
            description: "Time tracking and attendance with overtime forms.",
            keywords: "time tracking attendance",
            icon: "<circle cx=\"12\" cy=\"12\" r=\"10\"/><polyline points=\"12 6 12 12 16 14\"/>",
        }),
        app(AppSpec {
            id: "o365",
            title: "o365",
            category: "office",
            color: "#3b82f6",
            url: "/suite/o365/o365.html",
            description: "Unified office productivity integration: SP, Calendar, Drive and mail.",
            keywords: "office 365 unified productivity sp sharepoint",
            icon: "<rect x=\"2\" y=\"2\" width=\"9\" height=\"9\"/><rect x=\"13\" y=\"2\" width=\"9\" height=\"9\"/><rect x=\"2\" y=\"13\" width=\"9\" height=\"9\"/><rect x=\"13\" y=\"13\" width=\"9\" height=\"9\"/>",
        }),
        app(AppSpec {
            // #2016 — this is the *channel message* template catalog
            // (`marketing_templates`). The shipped app/bot starter templates
            // under `bottemplates/` are a different catalog (`app_templates`),
            // so the title has to say which one this is.
            id: "templates",
            title: "Message Templates",
            category: "office",
            color: "#ec4899",
            url: "/suite/templates/templates.html",
            description: "Channel message templates for email, WhatsApp, social, bot and notifications.",
            keywords: "templates message email whatsapp sms social channel",
            icon: "<rect x=\"3\" y=\"3\" width=\"18\" height=\"18\" rx=\"2\" ry=\"2\"/><line x1=\"3\" y1=\"9\" x2=\"21\" y2=\"9\"/><line x1=\"9\" y1=\"21\" x2=\"9\" y2=\"9\"/>",
        }),
        app(AppSpec {
            id: "designer",
            title: "Designer",
            category: "office",
            color: "#ec4899",
            url: "/suite/designer.html",
            description: "Low-code app and page designer.",
            keywords: "design lowcode builder",
            icon: "<path d=\"M12 19l7-7 3 3-7 7-3-3z\"/><path d=\"M18 13l-1.5-7.5L2 2l3.5 14.5L13 18l5-5z\"/><path d=\"M2 2l7.586 7.586\"/><circle cx=\"11\" cy=\"11\" r=\"2\"/>",
        }),
        app_always(AppSpec {
            id: "xrm",
            title: "XRM",
            category: "business",
            color: "#3b82f6",
            url: "/suite/xrm/xrm.html",
            description: "Customer relationship management with pipeline and deals.",
            keywords: "xrm extended relationship management customers investors pipeline",
            icon: "<path d=\"M17 21v-2a4 4 0 0 0-4-4H5a4 4 0 0 0-4 4v2\"/><circle cx=\"9\" cy=\"7\" r=\"4\"/><path d=\"M23 21v-2a4 4 0 0 0-3-3.87\"/><path d=\"M16 3.13a4 4 0 0 1 0 7.75\"/>",
        }),
        app(AppSpec {
            id: "people",
            title: "People",
            category: "business",
            color: "#3b82f6",
            url: "/suite/people/people.html",
            description: "Contact and lead management.",
            keywords: "contacts leads people",
            icon: "<path d=\"M17 21v-2a4 4 0 0 0-4-4H5a4 4 0 0 0-4 4v2\"/><circle cx=\"9\" cy=\"7\" r=\"4\"/><path d=\"M23 21v-2a4 4 0 0 0-3-3.87\"/><path d=\"M16 3.13a4 4 0 0 1 0 7.75\"/>",
        }),
        app(AppSpec {
            id: "campaigns",
            title: "Campaigns",
            category: "business",
            color: "#f59e0b",
            url: "/suite/campaigns/campaigns.html",
            description: "Marketing campaigns across channels.",
            keywords: "marketing campaigns",
            icon: "<path d=\"M22 12h-4l-3 9L9 3l-3 9H2\"/>",
        }),
        app(AppSpec {
            id: "lists",
            title: "Lists",
            category: "business",
            color: "#8b5cf6",
            url: "/suite/lists/lists.html",
            description: "Structured lists and data collections.",
            keywords: "lists data collection",
            icon: "<line x1=\"8\" y1=\"6\" x2=\"21\" y2=\"6\"/><line x1=\"8\" y1=\"12\" x2=\"21\" y2=\"12\"/><line x1=\"8\" y1=\"18\" x2=\"21\" y2=\"18\"/><line x1=\"3\" y1=\"6\" x2=\"3.01\" y2=\"6\"/><line x1=\"3\" y1=\"12\" x2=\"3.01\" y2=\"12\"/><line x1=\"3\" y1=\"18\" x2=\"3.01\" y2=\"18\"/>",
        }),
        app_always(AppSpec {
            id: "billing",
            title: "Billing",
            category: "business",
            color: "#22c55e",
            url: "/suite/billing/billing.html",
            description: "Invoices, quotes, payments and subscriptions.",
            keywords: "billing invoices payments",
            icon: "<rect x=\"1\" y=\"4\" width=\"22\" height=\"16\" rx=\"2\" ry=\"2\"/><line x1=\"1\" y1=\"10\" x2=\"23\" y2=\"10\"/>",
        }),
        app_always(AppSpec {
            id: "products",
            title: "Products",
            category: "business",
            color: "#84d669",
            url: "/suite/products/products.html",
            description: "Product catalog with items, services and price lists.",
            keywords: "products catalog price",
            icon: "<path d=\"M21 16V8a2 2 0 0 0-1-1.73l-7-4a2 2 0 0 0-2 0l-7 4A2 2 0 0 0 3 8v8a2 2 0 0 0 1 1.73l7 4a2 2 0 0 0 2 0l7-4A2 2 0 0 0 21 16z\"/><polyline points=\"3.27 6.96 12 12.01 20.73 6.96\"/><line x1=\"12\" y1=\"22.08\" x2=\"12\" y2=\"12\"/>",
        }),
        // #3321 — Vault credentials: metadata is searchable, secret values only
        // live in HashiCorp Vault and every reveal is audited.
        app(AppSpec {
            id: "vault",
            title: "Vault",
            category: "business",
            color: "#14b8a6",
            url: "/suite/vault/vault.html",
            description: "Team credentials with audited reveal, rotation and sharing.",
            keywords: "vault credentials secrets passwords rotation audit",
            icon: "<rect x=\"3\" y=\"11\" width=\"18\" height=\"11\" rx=\"2\"/><path d=\"M7 11V7a5 5 0 0 1 10 0v4\"/>",
        }),
        app(AppSpec {
            id: "tickets",
            title: "Tickets",
            category: "business",
            color: "#ef4444",
            url: "/suite/tickets/tickets.html",
            description: "Support tickets with AI triage and resolution.",
            keywords: "support tickets helpdesk",
            icon: "<path d=\"M14.5 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7.5L14.5 2z\"/><polyline points=\"14 2 14 8 20 8\"/><line x1=\"9\" y1=\"15\" x2=\"15\" y2=\"15\"/>",
        }),
        app(AppSpec {
            id: "hr",
            title: "HR",
            category: "business",
            color: "#ec4899",
            url: "/suite/hr/hr.html",
            description: "Human resources: employees, onboarding and requests.",
            keywords: "human resources employees",
            icon: "<path d=\"M17 21v-2a4 4 0 0 0-4-4H5a4 4 0 0 0-4 4v2\"/><circle cx=\"9\" cy=\"7\" r=\"4\"/><path d=\"M23 21v-2a4 4 0 0 0-3-3.87\"/><path d=\"M16 3.13a4 4 0 0 1 0 7.75\"/>",
        }),
        app(AppSpec {
            id: "banking",
            title: "Banking",
            category: "business",
            color: "#22c55e",
            url: "/suite/banking/banking.html",
            description: "Banking reconciliation and financial operations.",
            keywords: "banking finance reconcile",
            icon: "<line x1=\"12\" y1=\"1\" x2=\"12\" y2=\"23\"/><path d=\"M17 5H9.5a3.5 3.5 0 0 0 0 7h5a3.5 3.5 0 0 1 0 7H6\"/>",
        }),
    ]
}
