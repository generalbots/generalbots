// Check the published HTML, including links that must work without JavaScript.
import assert from "node:assert/strict";
import { existsSync, readFileSync } from "node:fs";
import { keywordDirectory } from "../src/lib/basic-keywords.js";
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
const redirects = {
  ...JSON.parse(readFileSync("../redirects.json", "utf8")),
  ...JSON.parse(readFileSync("guide-redirects.json", "utf8")),
};
const offline = new Set(["/introduction.html", "/12-ecosystem-reference/unit-coverage.html"]);
for (const path of offline) assert.ok(redirects[path], "Missing web destination for " + path);
const markdown = pages(books.legacy).filter(page => !offline.has(page.href));
const basic = keywordDirectory(markdown);
const refs = [...markdown, ...basic.extra];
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
    assert.doesNotMatch(href, /^https:\/\/generalbots\.org\/(?:reference|books|(?:lite|standard|ops|dev)\/en)\//, path);
    assert.ok(!redirects[href.split("#")[0]], "Link to retired URL on " + path + ": " + href);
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
const topics = new Set();
const listed = new Set();
for (const [, name, section] of directory.matchAll(/<details [^>]*data-topic="([^"]+)"[^>]*>([\s\S]*?)<\/details>/g)) {
  const id = section.match(/\bid="([^"]+)"/)?.[1];
  assert.ok(id && !topics.has(id), "Missing or duplicate topic: " + name);
  topics.add(id);
  const summary = section.match(/<summary\b[^>]*>([\s\S]*?)<\/summary>/)?.[1];
  assert.ok(summary?.includes(name), "Missing topic control: " + name);
  assert.ok(links(section).has("#main"), "No return link from " + name);
  const rows = [...section.matchAll(/<li\b[^>]*>\s*<a href="([^"]+)"/g)];
  assert.ok(rows.length && summary.includes(">" + rows.length + "<"), "Incorrect count for " + name);
  for (const [, href] of rows) {
    assert.ok(!listed.has(href), "Duplicate topic entry for " + href);
    listed.add(href);
  }
}
assert.equal(listed.size, refs.length);
assert.equal(topics.size, books.legacy.parts.filter(group => group.pages.some(page => !offline.has(page.href))).length);
for (const part of books.legacy.parts) {
  if (part.pages.every(page => offline.has(page.href))) continue;
  const name = part.title.replaceAll("&", "&amp;");
  const start = directory.indexOf('data-topic="' + name + '"');
  assert.ok(start >= 0, "Missing topic " + part.title);
  const members = links(directory.slice(start, directory.indexOf("</details>", start)));
  for (const { href } of part.pages) assert.ok(members.has(href), "Wrong topic for " + href);
}
assert.ok(listed.has("/05-multi-agent/index.html"));
assert.doesNotMatch(body, /more in this part|historical links|production readiness|unit test inventory|verification checklist/i);
for (const [from, target] of Object.entries(redirects)) {
  const to = target === "/books.html" ? "/books/index.html" : target;
  assert.ok(!found.has(from), "Old link in index: " + from);
  const page = read(from);
  assert.ok(page.includes('content="0;url=' + to + '"') && links(page).has(to), "Broken redirect: " + from);
  assert.ok(!page.includes("data-pagefind-body") && !redirects[to], "Stale page or redirect chain: " + from);
  assert.match(read(to), /<h1\b/);
}
assert.equal(redirects["/03-knowledge-ai/multi-agent-orchestration.html"], "/05-multi-agent/index.html");
assert.equal(redirects["/10-configuration-deployment/production-readiness.html"], "/10-configuration-deployment/operations/runbook-deploy-rollback.html");
assert.equal(redirects["/07-user-interface/suite-manual.html"], "/standard/en/index.html");
assert.equal(redirects["/assets/roadmap-complete.html"], indexUrl);
assert.equal(redirects["/assets/roadmap.html"], indexUrl);
assert.equal(redirects["/assets/project-report.html"], "/dev/en/01-the-machine/architecture-overview.html");
assert.equal(redirects["/09-security/security-checklist.html"], "/09-security/security-policy-admin.html");
for (const file of ["roadmap-complete.md", "project-treemap.svg", "roadmap.svg"]) {
  assert.ok(!existsSync("dist/assets/" + file), "Retired asset in the public build: " + file);
}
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

const az = read(basic.index.href);
const keywordLinks = links(az);
const registry = readFileSync("../src/04-basic-scripting/generated/index.md", "utf8");
const count = label => Number(registry.match(new RegExp(label + ": [*]{2}(\\d+)"))[1]);
const records = [...basic.byName.keys()].map(name =>
  basic.byName.get(name).entries.find(entry => entry.name === name));
const registrations = records.flatMap(entry => entry.forms);
assert.equal(registrations.filter(form => form.status === "registered").length, count("Composite keyword registrations"));
assert.equal(registrations.filter(form => form.status === "directive").length, count("compiler directives"));
assert.equal(records.filter(entry => entry.rewrite).length, count("rewrite aliases"));
for (const form of registrations) assert.ok(existsSync("../../" + form.source), form.source);
assert.ok(links(body.match(/<nav [^>]*aria-label="Quick lookup"[\s\S]*?<\/nav>/)[0]).has(basic.index.href));
assert.ok(links(read("/dev/en/12-reference/basic.html")).has(basic.index.href));
assert.equal(az.match(/data-keyword="/g)?.length, basic.bySlug.size);
for (const page of [...basic.notes, ...basic.bySlug.values()]) {
  assert.ok(keywordLinks.has(page.href), "Missing A–Z entry " + page.href);
  assert.ok(links(read(page.href)).has(basic.index.href), "No A–Z return link " + page.href);
}
for (const [name, page] of basic.byName) {
  const html = read(page.href);
  assert.ok(html.includes('id="registration"'), name);
  const { forms, binding, rewrite } = page.entries.find(entry => entry.name === name);
  assert.ok(forms.length || binding || rewrite, "No source for " + name);
  for (const { category, syntax, source } of forms) {
    assert.ok(html.replace(/<code\b[^>]*>/g, "<code>").includes("<code>" + syntax + "</code>"), "Missing syntax on " + page.href + ": " + syntax);
    assert.ok(html.includes(source), "Missing implementation for " + name);
    const table = read("/04-basic-scripting/generated/" + category + ".html");
    assert.ok(table.includes(`href="${page.href}"><code>${name}</code>`), "No keyword link for " + name);
  }
}
for (const name of ["TALK", "HEAR", "TALK TO", "LLM", "USE TOOL", "ON ERROR RESUME NEXT"]) {
  assert.equal(basic.byName.get(name).href, "/04-basic-scripting/keyword-" + name.toLowerCase().replaceAll(" ", "-") + ".html");
}
assert.equal(basic.byName.get("SEND SMS").href, "/04-basic-scripting/keyword-sms.html");
assert.equal(basic.byName.get("ADD MEMBER"), basic.byName.get("ADD_MEMBER"));
assert.equal(basic.byName.get("LLM").entries[0].forms.length, 2);
console.log(`BASIC A–Z: ${basic.byName.size} spellings, ${basic.bySlug.size} keyword pages, ${basic.notes.length} additional usage pages`);

const backlinks = new Map();
for (const { href, pageSlug } of refs) {
  assert.ok(found.has(href), `Reference index omits ${href}`);
  assert.ok(listed.has(href), `No topic for ${href}`);
  const page = read(href);
  checkPage(page, href);
  checkReference(page.match(/<main\b[\s\S]*?<\/main>/)[0], href);
  assert.ok(page.includes("data-pagefind-body"), href);
  const sidebar = links(page.match(/<nav [^>]*aria-label="Reference topics"[^>]*>[\s\S]*?<\/nav>/)?.[0] ?? "");
  assert.equal(sidebar.size, topics.size + 1, href);
  for (const id of topics) assert.ok(sidebar.has(indexUrl + "#" + id), href);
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
      assert.ok(!redirects[target], `Retired recommendation on ${href}: ${target}`);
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
