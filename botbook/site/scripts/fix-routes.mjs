#!/usr/bin/env node
/**
 * Astro `build.format: "file"` emits `lite/en.html` for the route `/lite/en/`.
 * The published BotBook layout expects `lite/en/index.html` next to the chapter
 * files, so move the landing page into its own directory after the build.
 */
import { existsSync, mkdirSync, renameSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = dirname(dirname(fileURLToPath(import.meta.url)));
const dist = join(root, "dist");

const candidates = [
  ["lite.html", "lite/index.html"],
  ["standard.html", "standard/index.html"],
  ["ops.html", "ops/index.html"],
  ["dev.html", "dev/index.html"],
  ["lite/en.html", "lite/en/index.html"],
  ["standard/en.html", "standard/en/index.html"],
  ["ops/en.html", "ops/en/index.html"],
  ["dev/en.html", "dev/en/index.html"],
  ["books.html", "books/index.html"],
  ["reference.html", "reference/index.html"],
];

for (const [from, to] of candidates) {
  const source = join(dist, from);
  const target = join(dist, to);
  if (!existsSync(source)) continue;
  mkdirSync(dirname(target), { recursive: true });
  renameSync(source, target);
  console.log(`fix-routes: ${from} -> ${to}`);
}
