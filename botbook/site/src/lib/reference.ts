import { legacyNav, type NavPage } from "./nav";

export const referenceUrl = "/reference/index.html";

// Match the most specific paths first. Every published page gets one home,
// including future SUMMARY entries that have no edition owner yet.
const subjects = [
  ["routes", "API routes", /^08-rest-api-tools\/generated\//],
  ["keywords", "BASIC keywords", /^04-basic-scripting\/(generated\/|keywords?-)/],
  ["schema", "Database schema", /^12-ecosystem-reference\/schema\//],
  ["templates", "Templates", /^(02-architecture-packages|04-basic-scripting)\/templates?[-/]/],
  ["connectors", "Connectors", /^06-channels\/connectors\//],
  ["apps", "Suite apps", /^07-user-interface\/apps\//],
  ["runbooks", "Operations runbooks", /^10-configuration-deployment\/operations\//],
  ["api", "APIs, WebSockets & tools", /^(08-rest-api-tools\/|07-user-interface\/ws-protocol$)/],
  ["agents", "Agents & orchestration", /^(05-multi-agent|13-ai-os)\//],
  ["architecture", "Architecture & packages", /^02-architecture-packages\//],
  ["basic", "BASIC scripting", /^04-basic-scripting\//],
  ["channels", "Channels & providers", /^06-channels\//],
  ["configuration", "Configuration & deployment", /^10-configuration-deployment\//],
  ["ecosystem", "Development & migrations", /^12-ecosystem-reference\//],
  ["hardware", "Hardware & scaling", /^11-hardware-scaling\//],
  ["knowledge", "Knowledge & AI", /^03-knowledge-ai\//],
  ["office", "Office files", /^14-office\//],
  ["security", "Security & access", /^09-security\//],
  ["setup", "Setup & sessions", /^01-getting-started\//],
  ["interface", "Suite interface", /^07-user-interface\//],
  ["archive", "Project history", /^(ROADMAP|assets\/roadmap-complete|VERIFICATION-CHECKLIST|executive-vision)$/],
  ["general", "General information", /.*/],
] as const;

export const topics = subjects.map(([id, title, pattern]) => ({
  id, title, pattern, pages: [] as NavPage[], aliases: [] as string[],
}));
export type Topic = (typeof topics)[number];
const bySlug = new Map<string, { page: NavPage; topic: Topic }>();

function label(page: NavPage): string {
  switch (page.pageSlug) {
    case "04-basic-scripting/generated/index": return "BASIC registrations & aliases";
    case "08-rest-api-tools/generated/index": return "REST route families";
    case "08-rest-api-tools/generated/api-ws": return "WebSocket routes";
    case "12-ecosystem-reference/schema/index": return "Database tables by domain";
    default: return page.title.replace(/^Chapter \d+:\s*/, "").replace(/^api-/, "API / ");
  }
}

for (const part of legacyNav.parts) {
  for (const [index, item] of part.pages.entries()) {
    const topic = topics.find(({ pattern }) => pattern.test(item.pageSlug))!;
    const page = { ...item, title: label(item) };
    topic.pages.push(page);
    // Keep bookmarks from the former part-based sidebar working.
    if (index === 0) topic.aliases.push(`part-${part.index}`);
    bySlug.set(item.pageSlug, { page, topic });
  }
}

const collator = new Intl.Collator("en", { numeric: true, sensitivity: "base" });
topics.sort((a, b) => collator.compare(a.title, b.title));
for (const topic of topics) {
  topic.pages.sort((a, b) => collator.compare(a.title, b.title));
}

export function reference(slug: string) {
  const entry = bySlug.get(slug);
  if (!entry) throw new Error(`Unpublished BotBook reference: ${slug}`);
  return entry;
}

export const shortcuts = [
  ["REST API", "08-rest-api-tools/generated/index"],
  ["WebSockets", "08-rest-api-tools/generated/api-ws"],
  ["BASIC", "04-basic-scripting/generated/index"],
  ["Database", "12-ecosystem-reference/schema/index"],
  ["Connectors", "06-channels/connectors/index"],
  ["Skills", "13-ai-os/skills-catalog"],
  ["Settings", "10-configuration-deployment/config-csv"],
  ["Runbooks", "10-configuration-deployment/operations/index"],
].map(([title, slug]) => ({ title, href: reference(slug).page.href }));
