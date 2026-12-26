import { rowId } from "./reference-terms.js";

const lookup = document.querySelector("#lookup");
const input = lookup.querySelector("input");
const reset = lookup.querySelector("[type=reset]");
const results = lookup.querySelector("#results");
const list = results.querySelector("ol");
const directory = document.querySelector("#directory");
const normalize = text => text.toLowerCase().replace(/[-_./\s]+/g, " ").trim();
const entries = [];
const basic = new Set(Array.from(directory.querySelectorAll("[data-keywords]"))
  .flatMap(item => item.dataset.keywords.split("|")));

for (const section of directory.querySelectorAll("[data-topic]")) {
  const topic = section.dataset.topic;
  for (const item of section.querySelectorAll("li")) {
    const link = item.querySelector("a");
    const title = link.textContent;
    const names = item.dataset.keywords?.split("|");
    entries.push({
      label: title, description: topic, href: link.pathname,
      key: normalize(title), context: normalize(topic + " " + link.pathname + " " + (names?.join(" ") ?? "")),
      priority: names ? -1 : 1, names,
    });
    if (!item.dataset.terms) continue;
    const headings = item.dataset.headings?.split("|");
    for (const [i, label] of item.dataset.terms.split("|").entries()) {
      if (link.pathname.startsWith("/04-basic-scripting/generated/") && basic.has(label)) continue;
      entries.push({
        label, description: title, href: link.pathname + "#" + (headings?.[i] ?? rowId(label)),
        key: normalize(label), context: normalize(topic + " " + title), technical: true,
        // A concrete signature is more useful than a grammar or alias inventory.
        priority: /\/(generated\/(grammar-summary|index)|gbot)\.html$/.test(link.pathname) ? 2 : 0,
      });
    }
  }
}

function show(matches) {
  const rows = document.createDocumentFragment();
  for (const result of matches) {
    const row = document.createElement("li");
    const link = document.createElement("a");
    const name = document.createElement(result.technical ? "code" : "span");
    const description = document.createElement("small");
    link.href = result.href;
    name.textContent = result.label;
    description.textContent = result.description;
    link.append(name, description);
    row.append(link);
    rows.append(row);
  }
  list.replaceChildren(rows);
}

function search() {
  const raw = input.value.trim();
  const literal = raw.toLowerCase();
  const query = normalize(raw);
  const words = query.split(" ");
  const path = /^(?:[a-z]+\s+)?\//i.test(raw);
  // Rank literal identifiers above normalized variants such as USE TOOL vs USE_TOOL.
  function score(entry) {
    if (entry.names?.includes(raw.toUpperCase())) return -1;
    if (entry.label === raw) return 0;
    if (entry.label.toLowerCase() === literal) return 1;
    if (entry.key === query) return 2;
    if (entry.key.startsWith(query)) return 3;
    if (entry.key.includes(query)) return 4;
    if (words.every(word => entry.key.includes(word))) return 5;
    return 6;
  }
  // Context alone may match a page, but should never return every row of a table.
  const matches = query ? entries.filter(({ key, context, label, href, technical }) => {
    if (path) return (technical ? label : href).toLowerCase().includes(literal);
    return (!technical || words.some(word => key.includes(word))) &&
      words.every(word => key.includes(word) || context.includes(word));
  }).map(entry => ({ ...entry, rank: score(entry) }))
    .sort((a, b) => a.rank - b.rank || a.priority - b.priority || a.label.length - b.label.length) : [];
  directory.hidden = !!query;
  reset.hidden = !input.value;
  results.hidden = !matches.length;
  lookup.querySelector("#matches").textContent = !query ? "" : matches.length
    ? matches.length + (matches.length === 1 ? " result" : " results")
    : "No matches. Try a shorter name or clear the search to browse topics.";
  show(matches);
}

function update() {
  const url = new URL(location.href);
  if (input.value) url.searchParams.set("q", input.value);
  else url.searchParams.delete("q");
  history.replaceState(history.state, "", url);
  search();
}

function restore() {
  const target = document.getElementById(location.hash.slice(1));
  const topic = target?.closest("details");
  if (topic) {
    topic.open = true;
    topic.querySelector("summary").scrollIntoView({ block: "start" });
  }
  // Old bookmarks remain valid. Share the descriptive topic URL from here.
  if (target && /^#(?:part-\d+|archive)$/.test(location.hash)) {
    const url = new URL(location.href);
    url.hash = topic?.querySelector(".entries").id ?? "";
    history.replaceState(history.state, "", url);
  }
  input.value = new URLSearchParams(location.search).get("q") ?? "";
  search();
}

input.addEventListener("input", update);
lookup.querySelector("form").addEventListener("submit", event => {
  event.preventDefault();
  list.querySelector("a")?.click();
});
input.form.addEventListener("reset", event => {
  event.preventDefault();
  input.value = "";
  update();
  input.focus();
});
for (const button of lookup.querySelectorAll(".examples button")) {
  button.addEventListener("click", () => {
    input.value = button.textContent;
    update();
    input.select();
  });
}
for (const topic of directory.querySelectorAll("details")) {
  topic.addEventListener("toggle", () => {
    const url = new URL(location.href);
    const id = topic.querySelector(".entries").id;
    if (topic.open) url.hash = id;
    else if (url.hash === "#" + id) url.hash = "";
    else return;
    history.replaceState(history.state, "", url);
  });
}
window.addEventListener("hashchange", restore);
window.addEventListener("pageshow", restore);
window.addEventListener("popstate", restore);
lookup.hidden = false;
restore();
