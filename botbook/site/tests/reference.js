// Check the published HTML, including links that must work without JavaScript.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { rowId } from "../src/lib/reference-terms.js";

const { books } = JSON.parse(readFileSync("src/data/nav.json", "utf8"));
const read = href => readFileSync("dist" + (href.endsWith("/") ? href + "index.html" : href), "utf8");
const links = html => new Set(Array.from(html.matchAll(/<a\b[^>]* href="([^"]+)"/g), m => m[1]));
const pages = book => book.parts.flatMap(part => part.pages);
const indexUrl = "/reference/index.html";
const index = read(indexUrl);
const body = index.match(/<main\b[^>]*>([\s\S]*?)<\/main>/)?.[1];
assert.ok(body, "Reference index has no main content");
assert.ok(index.includes(`rel="canonical" href="https://docs.generalbots.org${indexUrl}"`));
const found = links(body);
const refs = pages(books.legacy);
const guides = Object.values(books).filter(book => book.book !== "legacy");
const destinations = [...guides.map(book => `/${book.book}/en/`), indexUrl];

const ids = new Map();
const fragments = [];
function checkPage(html, path) {
  const nav = links(html.match(/<header\b[\s\S]*?<\/header>/)?.[0] ?? "");
  for (const url of destinations) assert.ok(nav.has(url), `Missing ${url} from header on ${path}`);
  ids.set(path, new Set(Array.from(html.matchAll(/\bid="([^"]+)"/g), match => match[1])));
  const base = new URL(path, "https://docs.generalbots.org");
  for (const href of links(html)) {
    if (!href.includes("#")) continue;
    const url = new URL(href, base);
    if (url.origin === base.origin && url.hash) {
      fragments.push([path, url.pathname, decodeURIComponent(url.hash.slice(1))]);
    }
  }
}

checkPage(index, indexUrl);
assert.match(body, /<h1\b[^>]*>Reference index<\/h1>/);
assert.match(body, /<input[^>]*id="filter"/);
assert.ok(body.indexOf('id="part-1"') < body.indexOf("<h1"), "Old bookmark must open at the index");
const directory = body.match(/<nav [^>]*aria-label="Browse by topic"[^>]*>[\s\S]*?<\/nav>/)?.[0];
assert.ok(directory, "No topic directory");
const topics = links(directory);
const archived = new Set();
const listed = new Set();
for (const [, section] of body.matchAll(/<section [^>]*data-topic="[^"]+"[^>]*>([\s\S]*?)<\/section>/g)) {
  const id = section.match(/\bid="([^"]+)"/)?.[1];
  if (id === "archive") {
    assert.ok(found.has("#archive") && !topics.has("#archive"), "History must be separate from current topics");
  } else {
    assert.ok(topics.delete("#" + id), `Unreachable or duplicate topic ${id}`);
  }
  assert.ok(links(section).has("#main"), `No return link from ${id}`);
  assert.ok(section.includes("<li"), `Empty topic ${id}`);
  for (const [, href] of section.matchAll(/<li\b[^>]*>\s*<a href="([^"]+)"/g)) {
    assert.ok(!listed.has(href), `Duplicate topic entry for ${href}`);
    listed.add(href);
    if (id === "archive") archived.add(href);
  }
}
assert.equal(topics.size, 0, "Directory contains a link without a topic");
assert.ok(archived.has("/assets/roadmap-complete.html"), "Missing historical roadmap");
assert.ok(archived.has("/03-knowledge-ai/multi-agent-orchestration.html"), "Retired duplicate in current topics");
assert.ok(!archived.has("/05-multi-agent/index.html"), "Current orchestration page archived");
for (const url of destinations.slice(0, -1)) assert.ok(found.has(url), `No direct guide link to ${url}`);
for (const href of found) {
  if (href.startsWith("#")) assert.ok(index.includes(`id="${href.slice(1)}"`), `Broken topic ${href}`);
}
for (let number = 0; number <= 16; number++) {
  assert.ok(body.includes(`id="part-${number}"`), `Missing bookmark ${number}`);
}

function checkReference(html, path) {
  const visible = html.replace(/<[^>]*>/g, " ").replace(/\s+/g, " ");
  const obsolete = visible.match(/\b(?:chapters?|part (?:[ivx]+|\d+))\b/i);
  assert.ok(!obsolete, `Book label "${obsolete?.[0]}" in reference ${path}`);
  assert.doesNotMatch(html, /href="(?:\/reference\/index\.html)?#part-\d+"/);
}
checkReference(body, indexUrl);
for (const term of ["GET /api/chat/models", "drive_files", "HEAR", "VAULT_TOKEN", "Plaid", "agent-browser"]) {
  assert.ok(body.match(/data-terms="[^"]+"/g)?.some(attr => attr.includes(term)), `Missing lookup term ${term}`);
}

const backlinks = new Map();
for (const { href, pageSlug } of refs) {
  assert.ok(found.has(href), `Reference index omits ${href}`);
  assert.ok(listed.has(href), `No topic for ${href}`);
  const page = read(href);
  checkPage(page, href);
  checkReference(page.match(/<main\b[\s\S]*?<\/main>/)[0], href);
  assert.equal(page.includes("data-pagefind-body"), !archived.has(href), href);
  assert.ok(page.includes(`data-page-slug="${pageSlug}"`), `Wrong page at ${href}`);
  backlinks.set(href, links(page));
}

// Check actual deep links, including alternate BASIC spellings and case-sensitive routes.
const entries = new Set();
for (const [, labels, attrs, path] of body.matchAll(/<li data-terms="([^"]+)"([^>]*)>\s*<a href="([^"]+)"/g)) {
  const headings = attrs.match(/data-headings="([^"]+)"/)?.[1].split("|");
  const terms = labels.split("|");
  if (headings) assert.equal(terms.length, headings.length, path);
  for (const [i, term] of terms.entries()) {
    const fragment = headings?.[i] ?? rowId(term);
    const url = path + "#" + fragment;
    assert.ok(ids.get(path)?.has(fragment), `Missing lookup destination ${url}`);
    assert.ok(!entries.has(url), `Ambiguous lookup destination ${url}`);
    entries.add(url);
  }
}
assert.ok(entries.has("/08-rest-api-tools/generated/api-chat.html#ref-GET-/api/chat/models"));
assert.ok(entries.has("/04-basic-scripting/generated/dialog.html#ref-TALK"));
assert.ok(entries.has("/12-ecosystem-reference/schema/drive.html#drive_files"));
assert.ok(entries.has("/10-configuration-deployment/context-config.html#ref-rag-mode"));
assert.ok(entries.has("/02-architecture-packages/gbot.html#ref-llm-cache"));
console.log(`Verified ${entries.size} technical lookup destinations`);

// A valid domain page may still be the wrong part of a split schema.
const tables = read("/12-ecosystem-reference/tables.html");
const rows = Array.from(tables.matchAll(/<tbody>([\s\S]*?)<\/tbody>/g))
  .flatMap(([, body]) => Array.from(body.matchAll(/<tr>([\s\S]*?)<\/tr>/g), m => m[1]));
assert.ok(rows.length > 0, "Database tables index is empty");
for (const row of rows) {
  const name = row.match(/<td><code>(\w+)<\/code>/)?.[1];
  const [target] = links(row);
  assert.ok(name && target?.startsWith("/12-ecosystem-reference/schema/"), row);
  const [path, fragment] = target.split("#");
  assert.ok(fragment === name && ids.get(path)?.has(name), `Wrong definition for ${name}: ${target}`);
}

let pairs = 0;
for (const guide of guides) {
  const cover = `/${guide.book}/en/`;
  const html = read(cover);
  checkPage(html, cover);
  const landing = links(html);
  for (const { href } of pages(guide)) {
    assert.ok(landing.has(href), `Missing guide chapter on landing: ${href}`);
    const page = read(href);
    checkPage(page, href);
    const block = page.match(/<nav [^>]*aria-label="Technical reference"[^>]*>[\s\S]*?<\/nav>/)?.[0];
    const targets = links(block ?? "");
    assert.ok(targets.delete(indexUrl) && targets.size, `Missing technical links on ${href}`);
    for (const target of targets) {
      assert.ok(!archived.has(target), `Retired recommendation on ${href}: ${target}`);
      assert.ok(backlinks.get(target)?.has(href), `Missing return link from ${target} to ${href}`);
      pairs++;
    }
  }
}
let checked = 0;
for (const [from, path, fragment] of fragments) {
  if (!ids.has(path)) continue;
  assert.ok(ids.get(path).has(fragment), `Missing ${path}#${fragment} linked from ${from}`);
  checked++;
}
console.log(`Reference index OK: ${refs.length} pages, ${guides.flatMap(pages).length} guide chapters, ${pairs} reciprocal links, ${checked} section links`);
