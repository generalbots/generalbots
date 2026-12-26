import { basicIndex, keywordDirectory } from "./basic-keywords";
import { legacyNav } from "./nav";
import guideRedirects from "../../guide-redirects.json";

export const referenceUrl = "/reference/index.html";

// SUMMARY owns the directory. These stable fragments also accept bookmarks
// created before the directory was organized by subject.
const subjects = [
  ["agents", "Agents & orchestration", 6, 14],
  ["routes", "API routes"],
  ["api", "APIs, WebSockets & tools", 9],
  ["architecture", "Architecture & packages", 3],
  ["keywords", "BASIC keywords"],
  ["basic", "BASIC scripting", 5],
  ["channels", "Channels & providers", 7],
  ["configuration", "Configuration & deployment", 11],
  ["connectors", "Connectors"],
  ["schema", "Database schema"],
  ["ecosystem", "Development & migrations", 13],
  ["general", "General information", 16],
  ["hardware", "Hardware & scaling", 12],
  ["knowledge", "Knowledge & AI", 4],
  ["office", "Office files", 15],
  ["runbooks", "Operations runbooks"],
  ["security", "Security & access", 10],
  ["setup", "Setup & sessions", 2],
  ["apps", "Suite apps"],
  ["interface", "Suite interface", 8],
  ["templates", "Templates"],
];

export const topics = subjects.map(([id, title, ...bookmarks]) => ({
  id, title, pages: [], aliases: bookmarks.map(number => `part-${number}`),
}));
// Each topic has one home. Every guide can still link to any reference.
export const directories = [
  ["standard", "Use the suite", ["apps", "interface", "office", "knowledge", "channels", "connectors", "general"]],
  ["ops", "Run a server", ["setup", "configuration", "security", "runbooks", "hardware", "architecture", "schema"]],
  ["dev", "Build and integrate", ["routes", "api", "keywords", "basic", "templates", "agents", "ecosystem"]],
].map(([book, title, ids]) => ({
  book, title, topics: ids.map(id => topics.find(topic => topic.id === id)),
}));
const bySlug = new Map();
const groups = new Map(topics.map(topic => [topic.title, topic]));

export const basic = keywordDirectory(legacyNav.parts.flatMap(part => part.pages));

function label(item) {
  const keyword = basic.bySlug.get(item.pageSlug);
  if (keyword) return keyword.title;
  if (item.pageSlug === "08-rest-api-tools/generated/index") return "REST route families";
  if (item.pageSlug === "08-rest-api-tools/generated/api-ws") return "WebSocket routes";
  return item.title.replace(/^api-/, "API / ");
}

for (const { title, pages } of legacyNav.parts) {
  const topic = groups.get(title);
  const items = topic?.id === "keywords" ? [...pages, ...basic.extra] : pages;
  for (const item of items) {
    // The offline landing page and CI inventory each have a web destination.
    if (guideRedirects[item.href]) continue;
    if (!topic) throw new Error(`Missing reference topic for SUMMARY heading: ${title}`);
    const page = { ...item, title: label(item) };
    topic.pages.push(page);
    bySlug.set(item.pageSlug, { page, topic });
  }
}
export const referenceCount = bySlug.size;

const collator = new Intl.Collator("en", { numeric: true, sensitivity: "base" });
for (const topic of topics) {
  // Keep the A–Z directory first, followed by individual pages and then tables.
  function rank(page) {
    if (topic.id !== "keywords") return 0;
    if (page.pageSlug === basicIndex) return 0;
    return basic.bySlug.has(page.pageSlug) ? 1 : 2;
  }
  topic.pages.sort((a, b) => rank(a) - rank(b) || collator.compare(a.title, b.title));
}

export function isReference(slug) {
  return bySlug.has(slug);
}

export function reference(slug) {
  const entry = bySlug.get(slug);
  if (!entry) throw new Error(`Unpublished BotBook reference: ${slug}`);
  return entry;
}

export const shortcuts = [
  ["REST API", "Methods and paths by service", "08-rest-api-tools/generated/index", "M8 6l-6 6 6 6M16 6l6 6-6 6M14 3l-4 18"],
  ["BASIC keywords A–Z", "Open a keyword’s own page", basicIndex, "M4 5l7 7-7 7M13 19h8"],
  ["Database tables", "Columns, keys and migrations", "12-ecosystem-reference/tables", "M4 6a8 3 0 1 0 16 0 8 3 0 1 0-16 0v12a8 3 0 0 0 16 0V6M4 12a8 3 0 0 0 16 0"],
  ["Connectors", "Providers and supported actions", "06-channels/connectors/index", "M9 15l6-6M10 7l3-3a5 5 0 0 1 7 7l-3 3M14 17l-3 3a5 5 0 0 1-7-7l3-3"],
  ["Environment variables", "Startup values and their sources", "10-configuration-deployment/environment-variables", "M3 7h4m5 0h9M3 17h9m5 0h4M7 7a2.5 2.5 0 1 0 5 0 2.5 2.5 0 1 0-5 0M12 17a2.5 2.5 0 1 0 5 0 2.5 2.5 0 1 0-5 0"],
  ["Runbooks", "Deployment and recovery", "10-configuration-deployment/operations/index", "M2 12h5l3-9 4 18 3-9h5"],
].map(([title, description, slug, icon]) => ({ title, description, icon, href: reference(slug).page.href }));
