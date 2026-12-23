import ledger from "../../../editions/absorbed.json";
import { books } from "./books";
import { flatPagesFor, legacyNav, type FlatPage, type NavPage } from "./nav";
import { reference } from "./reference";

// The ledger records exclusive ownership. A reader can also need a page owned
// by another edition, or a generated table (which has no narrative owner).
const guides = new Map(books.flatMap(({ id }) =>
  flatPagesFor(id).map(page => [`${id}/${page.pageSlug}`, page] as const)));
const byGuide = new Map<string, Set<NavPage>>();
const byReference = new Map<string, Set<FlatPage>>();

function connect(key: string, slug: string) {
  const guide = guides.get(key);
  if (!guide) throw new Error(`Unpublished BotBook guide: ${key}`);
  const { page } = reference(slug);
  if (!byGuide.has(key)) byGuide.set(key, new Set());
  if (!byReference.has(slug)) byReference.set(slug, new Set());
  byGuide.get(key)!.add(page);
  byReference.get(slug)!.add(guide);
}

const api = "08-rest-api-tools/generated";
const basic = "04-basic-scripting/generated";
const schema = "12-ecosystem-reference/schema";
const apps = "07-user-interface/apps";
const config = "10-configuration-deployment";
const network = "02-architecture-packages/network-contract";
const connectors = "06-channels/connectors/index";
const settings = `${config}/config-csv`;
const runbooks = `${config}/operations/index`;

// Lead with lookup tables on the pages that teach readers to use them.
const highlights: Record<string, string[]> = {
  "dev/12-reference/rest-api": [`${api}/index`, `${api}/api-chat`, network],
  "dev/12-reference/websocket": [`${api}/api-ws`, "07-user-interface/ws-protocol"],
  "dev/12-reference/basic": [`${basic}/index`, `${basic}/grammar-summary`, `${basic}/dialog`],
  "dev/12-reference/schema-catalog-cli": [`${schema}/index`, "12-ecosystem-reference/cli-reference", connectors],
  "dev/04-assistant-ai/basic-runtime": [`${basic}/index`, `${basic}/grammar-summary`],
  "dev/08-apis/basic-api-codegen": [`${basic}/index`, `${basic}/grammar-summary`],
  "dev/08-apis/rest-api": [`${api}/index`],
  "dev/08-apis/websocket-api": [`${api}/api-ws`],
  "dev/08-apis/api-catalog-endpoints": [`${api}/index`, connectors],
  "dev/05-data/models-and-database": [`${schema}/index`],
  "lite/13-reference/privacy-checklist": ["07-user-interface/consent-prompts", "13-ai-os/consent-system"],
  "lite/07-agent-limits/local-model-basics": ["11-hardware-scaling/local-llm"],
  "lite/07-agent-limits/free-model-limits": ["06-channels/llm-providers"],
  "lite/13-reference/screen-map": ["07-user-interface/apps/desktop"],
  "ops/04-configure/environment-variables": [`${config}/environment-variables`, settings],
  "ops/08-data/database-model": [`${schema}/index`, "12-ecosystem-reference/tables"],
  "ops/13-reference/ports-paths": [network, "11-hardware-scaling/multi-machine"],
  "ops/13-reference/environment-variables": [`${config}/environment-variables`, settings, `${config}/secrets-management`],
  "ops/13-reference/hardware-scale": ["10-configuration-deployment/system-limits", "11-hardware-scaling/multi-machine", "11-hardware-scaling/hyperscale-cells"],
  "ops/appendices/runbooks": [runbooks],
  "standard/02-talk/chat": [`${apps}/chat`, `${api}/api-chat`],
  "standard/04-data/sheet": [`${apps}/sheet`, `${api}/api-sheet`],
  "standard/09-automate/connectors-webhooks": [connectors, "06-channels/signature-matrix"],
  "standard/09-automate/automations": ["13-ai-os/automations", `${basic}/index`],
  "standard/13-reference/keyboard-reference": [`${apps}/chat`, `${apps}/sheet`],
  "standard/13-reference/known-limits": ["14-office/current-limitations", "09-security/office-active-content"],
};
for (const [key, slugs] of Object.entries(highlights)) {
  for (const slug of slugs) connect(key, slug);
}

for (const [key, sources] of Object.entries(ledger.owners)) {
  for (const source of sources) connect(key, source.replace(/\.md$/, "").replace(/\/README$/, "/index"));
}

for (const { pages } of legacyNav.parts) {
  for (const { pageSlug: slug } of pages) {
    if (slug.startsWith(api + "/")) {
      connect(slug === api + "/api-ws" ? "dev/12-reference/websocket" : "dev/12-reference/rest-api", slug);
    } else if (slug.startsWith(basic + "/")) {
      connect("dev/12-reference/basic", slug);
    } else if (slug.startsWith(schema + "/")) {
      connect("dev/12-reference/schema-catalog-cli", slug);
    }
  }
}

// Task guides without a dedicated chapter share a reference with related tasks.
const related: [RegExp, string][] = [
  [/\/appendices\/glossary|glossary$/, "glossary"],
  [/contact$|support-links|feedback|ask-for-help|report-problem/, "contact/index"],
  [/what-is-new|release-notes/, "03-knowledge-ai/whats-new"],
  [/sign-in|profile-security/, "09-security/user-auth"],
  [/language/, "07-user-interface/i18n/index"],
  [/appearance|themes|change-look/, "02-architecture-packages/gbtheme"],
  [/preferences|notifications|settings\//, `${apps}/settings`],
  [/^lite\/(02-drive|08-files|09-recipes)|file-location|missing-file|file-will-not-open/, `${apps}/drive`],
  [/^lite\/(03-agent|07-agent-limits)/, "13-ai-os/agent-mode"],
  [/^lite\/05-privacy|privacy-checklist/, "13-ai-os/consent-system"],
  [/^lite\/01-talk|chat-failed|attachments-memory/, `${apps}/chat`],
  [/^lite\/(06-help|11-help)|something-does-not-load/, "12-ecosystem-reference/troubleshooting"],
  [/^lite\//, "01-getting-started/quick-start"],
  [/import-export/, `${apps}/sheet`],
  [/scheduled-work/, "04-basic-scripting/keyword-set-schedule"],
  [/channel-is-silent|^dev\/07-channels/, "06-channels/channels"],
  [/app-support-matrix|support-matrix|app-registry/, "07-user-interface/app-support-matrix"],
  [/^standard\//, "07-user-interface/suite-manual"],
  [/^ops\/(01-install|02-more-installs)/, "01-getting-started/installation"],
  [/^ops\/03-first-day|^ops\/07-people/, "09-security/organizations"],
  [/^ops\/08-data|^dev\/05-data/, `${schema}/index`],
  [/^ops\/10-ai/, `${config}/llm-config`],
  [/^ops\/05-services/, "02-architecture-packages/services"],
  [/^ops\//, runbooks],
  [/^dev\/03-core-engine|^dev\/09-security/, "09-security/index"],
  [/^dev\/11-extending/, "06-channels/llm-providers"],
  [/^dev\//, "02-architecture-packages/architecture"],
];
for (const key of guides.keys()) {
  if (byGuide.has(key)) continue;
  const match = related.find(([test]) => test.test(key));
  if (match) connect(key, match[1]);
}

export function referencesFor(key: string) {
  return Array.from(byGuide.get(key) ?? []);
}

export function guidesFor(slug: string) {
  return Array.from(byReference.get(slug) ?? []);
}
