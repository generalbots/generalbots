// The Rust generators own these three inventories. Join their output by BASIC
// spelling, preserving distinct signatures, and reuse the original usage URLs.
import { readFileSync } from "node:fs";

const root = "04-basic-scripting/";
const generated = root + "generated/";
export const basicIndex = "reference/basic";
const key = name => name.toLowerCase().replaceAll(" ", "-");
const stem = name => root + "keyword-" + key(name);
const text = cell => cell.replace(/^`|`$/g, "");

function rows(slug, heading, width) {
  const source = readFileSync("../src/" + slug + ".md", "utf8");
  const table = source.split("\n## " + heading + "\n")[1]?.split("\n## ")[0];
  if (!table) throw new Error("Missing BASIC table: " + slug + " / " + heading);
  return table.split("\n").filter(line => line.startsWith("| `")).map(line => {
    const cells = line.slice(2, -2).split(" | ").map(text);
    if (cells.length !== width || !/^[A-Z0-9_ ]+$/.test(cells[0])) {
      throw new Error("Unexpected BASIC registration in " + slug + ": " + line);
    }
    return cells;
  });
}

export function keywordDirectory(pages) {
  const authored = new Map(pages.filter(p => p.pageSlug.startsWith(root + "keyword-"))
    .map(p => [p.pageSlug, p]));
  const records = new Map();
  function record(name) {
    if (!records.has(name)) records.set(name, { name, forms: [] });
    return records.get(name);
  }
  for (const { pageSlug } of pages) {
    if (!pageSlug.startsWith(generated) || /\/(index|grammar-summary)$/.test(pageSlug)) continue;
    for (const [name, syntax, status, source, , purpose] of rows(pageSlug, "Keywords", 6)) {
      record(name).forms.push({ syntax, status, source, purpose, category: pageSlug.slice(generated.length) });
    }
  }
  for (const [name, kind, arity, feature, source, fixture] of rows(generated + "index", "Verified bindings (default build)", 7)) {
    record(name).binding = { kind, arity, feature, source, fixture };
  }
  for (const [name, call, args] of rows(generated + "grammar-summary", "Rewrite aliases", 3)) {
    record(name).rewrite = { call, args };
  }

  const bySlug = new Map();
  const byName = new Map();
  for (const entry of records.values()) {
    const { name } = entry;
    // The compiler rewrites some spaced keywords to underscore spellings.
    // Keep both signatures on the same page when they share a written form.
    const written = name.replaceAll("_", " ");
    const preferred = records.has(written) ? written : name;
    const slug = preferred === "QR CODE" ? root + "keyword-qrcode"
      : preferred === "SEND SMS" ? root + "keyword-sms"
      : authored.has(stem(written)) ? stem(written) : stem(preferred);
    if (!bySlug.has(slug)) {
      bySlug.set(slug, {
        pageSlug: slug, title: preferred, href: "/" + slug + ".html",
        authored: authored.has(slug), entries: [],
      });
    }
    const page = bySlug.get(slug);
    page.entries.push(entry);
    byName.set(name, page);
  }
  const notes = [...authored.values()].filter(p => !bySlug.has(p.pageSlug));
  const index = { pageSlug: basicIndex, href: "/" + basicIndex + ".html", title: "BASIC keywords A–Z" };
  const extra = [index, ...[...bySlug.values()].filter(p => !p.authored)];
  return { index, bySlug, byName, notes, extra };
}
