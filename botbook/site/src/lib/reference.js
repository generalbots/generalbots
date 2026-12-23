import { legacyNav } from "./nav";

export const referenceUrl = "/reference/index.html";

// Match the most specific paths first. Every published page gets one home,
// including future SUMMARY entries that have no edition owner yet.
const subjects = [
  ["routes", "API routes", /^08-rest-api-tools\/generated\//],
  ["keywords", "BASIC keywords", /^04-basic-scripting\/(generated\/|keywords?-)/],
  ["schema", "Database schema", /^12-ecosystem-reference\/(schema(\/|$)|tables$|relationships$)/],
  ["templates", "Templates", /^(02-architecture-packages|04-basic-scripting)\/templates?[-/]/],
  ["connectors", "Connectors", /^06-channels\/connectors\//],
  ["apps", "Suite apps", /^07-user-interface\/apps\//],
  ["runbooks", "Operations runbooks", /^10-configuration-deployment\/operations\//],
  ["channels", "Channels & providers", /^(06-channels\/|07-user-interface\/how-to\/connect-whatsapp$|08-rest-api-tools\/whatsapp-api$|10-configuration-deployment\/sms-providers$)/],
  ["api", "APIs, WebSockets & tools", /^(08-rest-api-tools\/|07-user-interface\/ws-protocol$)/],
  ["agents", "Agents & orchestration", /^(05-multi-agent|13-ai-os)\//],
  ["architecture", "Architecture & packages", /^02-architecture-packages\//],
  ["basic", "BASIC scripting", /^04-basic-scripting\//],
  ["configuration", "Configuration & deployment", /^10-configuration-deployment\//],
  ["ecosystem", "Development & migrations", /^12-ecosystem-reference\//],
  ["hardware", "Hardware & scaling", /^11-hardware-scaling\//],
  ["knowledge", "Knowledge & AI", /^03-knowledge-ai\//],
  ["office", "Office files", /^14-office\//],
  ["security", "Security & access", /^09-security\//],
  ["setup", "Setup & sessions", /^01-getting-started\//],
  ["interface", "Suite interface", /^07-user-interface\//],
  ["archive", "Project history & retired pages", /^(ROADMAP|assets\/roadmap-complete|VERIFICATION-CHECKLIST|executive-vision)$/],
  ["general", "General information", /.*/],
];

export const topics = subjects.map(([id, title, pattern]) => ({
  id, title, pattern, pages: [], aliases: [],
}));
const bySlug = new Map();

function label(page) {
  switch (page.pageSlug) {
    case "04-basic-scripting/generated/index": return "BASIC registrations & aliases";
    case "08-rest-api-tools/generated/index": return "REST route families";
    case "08-rest-api-tools/generated/api-ws": return "WebSocket routes";
    case "12-ecosystem-reference/schema/index": return "Database tables by domain";
    case "10-configuration-deployment/context-config": return "Context, retrieval and cache settings";
    case "02-architecture-packages/gbot": return "Bot settings and imported keys";
    default: return page.title.replace(/^Chapter \d+:\s*/, "").replace(/^api-/, "API / ");
  }
}

// Keep old bookmarks and inbound links without presenting a retired stub as
// a current answer. Match explicit notices, not incidental mentions of retirement.
const archive = topics.find(topic => topic.id === "archive");
const notice = /^(?:Historical chapter\.|This (?:page|chapter) is (?:retired|historical)\b|This (?:page|chapter) has been (?:redistributed|consolidated)\b|The maintained version of this page is )/;
for (const part of legacyNav.parts) {
  for (const [index, item] of part.pages.entries()) {
    const subject = topics.find(({ pattern }) => pattern.test(item.pageSlug));
    const topic = notice.test(item.description) ? archive : subject;
    const page = { ...item, title: label(item), archived: topic === archive };
    topic.pages.push(page);
    // Front matter and Historical are entry bookmarks, not technical topics.
    if (index === 0 && part.index > 1) subject.aliases.push(`part-${part.index}`);
    bySlug.set(item.pageSlug, { page, topic });
  }
}

const collator = new Intl.Collator("en", { numeric: true, sensitivity: "base" });
topics.sort((a, b) => collator.compare(a.title, b.title));
for (const topic of topics) {
  topic.pages.sort((a, b) => collator.compare(a.title, b.title));
}

export function reference(slug) {
  const entry = bySlug.get(slug);
  if (!entry) throw new Error(`Unpublished BotBook reference: ${slug}`);
  return entry;
}

export const shortcuts = [
  ["REST API", "Methods and paths by service", "08-rest-api-tools/generated/index", "M8 6l-6 6 6 6M16 6l6 6-6 6M14 3l-4 18"],
  ["BASIC keywords", "Signatures, functions and aliases", "04-basic-scripting/generated/index", "M4 5l7 7-7 7M13 19h8"],
  ["Database tables", "Columns, keys and migrations", "12-ecosystem-reference/tables", "M4 6a8 3 0 1 0 16 0 8 3 0 1 0-16 0v12a8 3 0 0 0 16 0V6M4 12a8 3 0 0 0 16 0"],
  ["Connectors", "Providers and supported actions", "06-channels/connectors/index", "M9 15l6-6M10 7l3-3a5 5 0 0 1 7 7l-3 3M14 17l-3 3a5 5 0 0 1-7-7l3-3"],
  ["Environment variables", "Startup values and their sources", "10-configuration-deployment/environment-variables", "M3 7h4m5 0h9M3 17h9m5 0h4M7 7a2.5 2.5 0 1 0 5 0 2.5 2.5 0 1 0-5 0M12 17a2.5 2.5 0 1 0 5 0 2.5 2.5 0 1 0-5 0"],
  ["Runbooks", "Deployment and recovery", "10-configuration-deployment/operations/index", "M2 12h5l3-9 4 18 3-9h5"],
].map(([title, description, slug, icon]) => ({ title, description, icon, href: reference(slug).page.href }));
