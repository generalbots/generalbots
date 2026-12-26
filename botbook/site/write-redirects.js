// The Astro deployment serves static files and does not import mdBook's Caddy
// rules. Keep old bookmarks usable even on a file server with no rewrite rules.
import { existsSync, mkdirSync, writeFileSync } from "node:fs";
import { dirname } from "node:path";
import technical from "../redirects.json" with { type: "json" };
import guides from "./guide-redirects.json" with { type: "json" };

const paths = new Map([...Object.entries(technical), ...Object.entries(guides)]);
if (paths.size !== Object.keys(technical).length + Object.keys(guides).length) {
  throw new Error("A bookmark has multiple destinations");
}
const local = /^\/(?:[\w.-]+\/)*[\w.-]+\.html$/;
for (const [from, target] of paths) {
  // Astro serves the mdBook selector at a directory URL.
  const to = target === "/books.html" ? "/books/index.html" : target;
  if (![from, to].every(path => local.test(path) && !path.includes("/../") && !path.includes("/./"))) {
    throw new Error(`Invalid redirect: ${from} → ${to}`);
  }
  if (paths.has(to) || !existsSync("dist" + to)) throw new Error(`Unresolved bookmark: ${from} → ${to}`);
  const path = "dist" + from;
  mkdirSync(dirname(path), { recursive: true });
  writeFileSync(path, `<!doctype html>
<html lang="en"><head>
<meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>Page moved · General Bots</title>
<meta name="robots" content="noindex">
<link rel="canonical" href="https://docs.generalbots.org${to}">
<meta http-equiv="refresh" content="0;url=${to}">
</head><body data-pagefind-ignore="all"><main>
<h1>Page moved</h1>
<a href="${to}">Open the current documentation</a>
</main></body></html>\n`, { flag: "wx" });
}
console.log(`Resolved ${paths.size} old URLs to current documentation`);
