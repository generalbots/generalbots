export type BookId = "lite" | "standard" | "ops" | "dev";

export type BookMeta = {
  id: BookId;
  number: string;
  name: string;
  short: string;
  headline: string;
  accent: string;
  lede: string;
  description: string;
  cta: string;
  audience: string;
};

export const books: BookMeta[] = [
  {
    id: "lite",
    number: "01",
    name: "GB Lite",
    short: "Lite",
    headline: "The friendly guide to your ",
    accent: "local AI.",
    lede: "GB Lite runs on your computer, keeps your files in one place, and answers in plain language. This book shows you where to click, what to expect, and how to get back on track — without server jargon.",
    description:
      "For people who want to use the app, not administer it. Chat, files, the agent, privacy, and what to do when something goes wrong — in plain language.",
    cta: "Start with the basics",
    audience: "For everyone",
  },
  {
    id: "standard",
    number: "02",
    name: "Standard",
    short: "Standard",
    headline: "The everyday ",
    accent: "manual.",
    lede: "Documents, Sheets, Mail, Calendar, Knowledge and Automations — the suite as a person uses it during a working day. Every screen, every setting, and the result you should expect.",
    description:
      "The everyday manual for Word and Excel users: the suite, Documents, Sheets, Mail, Calendar, Knowledge and Automations.",
    cta: "Open the manual",
    audience: "For the working day",
  },
  {
    id: "ops",
    number: "03",
    name: "Ops",
    short: "Ops",
    headline: "Run it, ",
    accent: "recover it.",
    lede: "Install, operate, upgrade and recover a live General Bots server. Ports and services, identity and storage, backups and quotas — plus the runbooks for the days when something breaks.",
    description:
      "Install, run, upgrade and recover the server. Ports, services, backups, security, quotas and the support matrix.",
    cta: "Open the runbook",
    audience: "For operators",
  },
  {
    id: "dev",
    number: "04",
    name: "Dev",
    short: "Dev",
    headline: "Read the ",
    accent: "machine.",
    lede: "The source-level map of the platform: the Rust workspace, the BASIC runtime, AI pipelines, channel adapters, the app registry and every API surface.",
    description:
      "The source-level map: Rust crates, the BASIC runtime, AI pipelines, channels, APIs, testing and extension points.",
    cta: "Open the map",
    audience: "For developers",
  },
];

export const bookIds = books.map((book) => book.id);

export function bookMeta(id: string): BookMeta | undefined {
  return books.find((book) => book.id === id);
}
