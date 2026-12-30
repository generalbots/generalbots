#!/usr/bin/env bash
# Deterministic offline validation and packaging for the BotPlugin extension.
# Usage: scripts/build-botplugin.sh --out DIR
# Produces general-bots-botplugin-firefox.xpi, general-bots-botplugin-brave.zip
# and SHA256SUMS in DIR. No browser is required.
set -euo pipefail

usage() {
  cat <<'EOF'
Usage: scripts/build-botplugin.sh --out DIR

Validates botplugin/ (manifest JSON, referenced files, JS syntax, locale key
parity and manifest hygiene) and writes deterministic Firefox and Brave
extension packages plus SHA256SUMS into DIR.
EOF
}

script_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$script_dir/.." && pwd)
out="${GB_BOTPLUGIN_OUT:-${TMPDIR:-/tmp}/general-bots-botplugin-dist}"

while [[ $# -gt 0 ]]; do
  case "$1" in
    --out)
      [[ $# -ge 2 ]] || { usage >&2; exit 2; }
      out=$2
      shift 2
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    *)
      echo "Unknown argument: $1" >&2
      usage >&2
      exit 2
      ;;
  esac
done

command -v node >/dev/null || { echo "node is required" >&2; exit 1; }
command -v zip >/dev/null || { echo "zip is required" >&2; exit 1; }
command -v unzip >/dev/null || { echo "unzip is required" >&2; exit 1; }
command -v sha256sum >/dev/null || { echo "sha256sum is required" >&2; exit 1; }

botplugin="$root/botplugin"
manifest="$botplugin/manifest.json"

fail() {
  echo "botplugin validation failed: $*" >&2
  exit 1
}

[[ -f "$manifest" ]] || fail "missing botplugin/manifest.json"

# Validate source manifest, referenced files, extension pages and locale parity.
BOTPLUGIN_ROOT="$botplugin" node <<'NODE'
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const root = process.env.BOTPLUGIN_ROOT;
const fail = (message) => {
  console.error("botplugin validation failed: " + message);
  process.exit(1);
};
const read = (rel) => {
  try {
    return fs.readFileSync(path.join(root, rel), "utf8");
  } catch (error) {
    return fail("missing file botplugin/" + rel);
  }
};

let manifest;
try {
  manifest = JSON.parse(read("manifest.json"));
} catch (error) {
  fail("invalid botplugin/manifest.json: " + error.message);
}

if (manifest.manifest_version !== 3) fail("manifest must use manifest_version 3");
if (typeof manifest.name !== "string" || !manifest.name.trim()) fail("manifest name is missing");
if (!/^\d+\.\d+\.\d+$/.test(String(manifest.version || ""))) fail("manifest version must be x.y.z");
if (typeof manifest.description !== "string" || !manifest.description.trim()) {
  fail("manifest description is missing");
}
const permissions = manifest.permissions || [];
const forbiddenPermissions = ["clipboardRead", "clipboardWrite"];
for (const permission of forbiddenPermissions) {
  if (permissions.includes(permission)) fail("forbidden permission: " + permission);
}
const broadPatterns = ["<all_urls>", "*://*/*", "http://*/*", "https://*/*"];
const hostPermissions = manifest.host_permissions || [];
if (!Array.isArray(hostPermissions) || hostPermissions.length === 0) {
  fail("host_permissions must be an explicit allowlist");
}
for (const pattern of hostPermissions) {
  if (typeof pattern !== "string" || !pattern) fail("empty host permission");
  if (broadPatterns.includes(pattern)) fail("broad host permission: " + pattern);
}
if (manifest.background && typeof manifest.background.service_worker !== "string") {
  fail("MV3 background.service_worker is required");
}
if (manifest.default_locale !== "en") {
  fail("manifest default_locale must be \"en\" for extension locales");
}
if (!manifest.action || !manifest.action.default_popup) fail("action.default_popup is missing");
if (!manifest.options_page) fail("options_page is missing");

const refs = [];
const add = (value) => {
  if (Array.isArray(value)) value.forEach(add);
  else if (typeof value === "string" && value) refs.push(value);
};
add(manifest.background && manifest.background.service_worker);
add(manifest.background && manifest.background.scripts);
add(manifest.action && manifest.action.default_popup);
add(manifest.action && manifest.action.default_icon);
add(manifest.options_page);
add(manifest.icons ? Object.values(manifest.icons) : []);
for (const entry of manifest.content_scripts || []) {
  add(entry.js);
  add(entry.css);
}
for (const entry of manifest.web_accessible_resources || []) add(entry.resources);

for (const ref of refs) {
  if (ref.includes("*")) {
    const dir = path.dirname(ref);
    const base = path.basename(ref);
    const prefix = base.split("*")[0];
    const suffix = base.split("*").slice(1).join("*");
    const fullDir = path.join(root, dir);
    const entries = fs.existsSync(fullDir) ? fs.readdirSync(fullDir) : [];
    if (!entries.some((name) => name.startsWith(prefix) && name.endsWith(suffix))) {
      fail("manifest glob matches no file: botplugin/" + ref);
    }
  } else if (!fs.existsSync(path.join(root, ref))) {
    fail("manifest references missing file: botplugin/" + ref);
  }
}

const htmlPages = ["options.html", "popup.html"];
for (const page of htmlPages) {
  const html = read(page);
  if (!/<html[^>]*\blang="en"/i.test(html)) fail(page + " is missing lang=\"en\"");
  for (const match of html.matchAll(/<script\s+[^>]*\bsrc="([^"]+)"/gi)) {
    if (/^(?:https?:)?\/\//i.test(match[1])) fail(page + " loads remote script " + match[1]);
    if (!fs.existsSync(path.join(root, match[1]))) fail(page + " references missing script " + match[1]);
  }
  for (const match of html.matchAll(/<link\s+[^>]*\bhref="([^"]+)"/gi)) {
    if (/^(?:https?:)?\/\//i.test(match[1])) fail(page + " loads remote stylesheet " + match[1]);
    if (!fs.existsSync(path.join(root, match[1]))) fail(page + " references missing stylesheet " + match[1]);
  }
}

const context = vm.createContext({});
context.globalThis = context;
for (const file of [
  "office/00_i18n.js",
  "office/00_office_i18n.js",
  "office/00_shortcuts_i18n.js"
]) {
  try {
    vm.runInContext(read(file), context, { filename: "botplugin/" + file });
  } catch (error) {
    fail("locale script " + file + " failed: " + error.message);
  }
}
const i18n = context.GBOfficeI18n;
const expectedLocales = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
if (!i18n || !i18n.CATALOGS) fail("GBOfficeI18n catalogs were not defined");
if (JSON.stringify(i18n.LOCALES) !== JSON.stringify(expectedLocales)) {
  fail("GBOfficeI18n LOCALES does not match the 10 extension locales");
}
const baseKeys = Object.keys(i18n.CATALOGS.en || {}).sort();
if (baseKeys.length === 0) fail("en locale catalog is empty");
for (const locale of expectedLocales) {
  const catalog = i18n.CATALOGS[locale];
  if (!catalog) fail("missing locale catalog: " + locale);
  const keys = Object.keys(catalog).sort();
  if (JSON.stringify(keys) !== JSON.stringify(baseKeys)) {
    const missing = baseKeys.filter((key) => !keys.includes(key));
    const extra = keys.filter((key) => !baseKeys.includes(key));
    fail("locale key parity mismatch for " + locale +
      " missing=" + JSON.stringify(missing) + " extra=" + JSON.stringify(extra));
  }
  for (const key of keys) {
    if (typeof catalog[key] !== "string" || !catalog[key].trim()) {
      fail("blank locale string " + locale + ":" + key);
    }
  }
}
for (const page of htmlPages) {
  const html = read(page);
  for (const match of html.matchAll(/data-office-i18n="([^"]+)"/g)) {
    if (!baseKeys.includes(match[1])) {
      fail(page + " uses unknown locale key " + match[1]);
    }
  }
}

// Extension-native _locales catalogs (chrome.i18n.getMessage) must stay
// complete and non-blank for the 10 shipped browser locales.
const localeFolders = {
  en: "en", it: "it", ru: "ru", "pt-BR": "pt_BR", es: "es",
  fr: "fr", de: "de", ja: "ja", ko: "ko", "zh-CN": "zh_CN"
};
const expectedFolders = expectedLocales.map((locale) => localeFolders[locale]);
const localesRoot = path.join(root, "_locales");
if (!fs.existsSync(localesRoot)) fail("missing botplugin/_locales directory");
const actualFolders = fs.readdirSync(localesRoot, { withFileTypes: true })
  .filter((entry) => entry.isDirectory())
  .map((entry) => entry.name)
  .sort();
const sortedExpectedFolders = expectedFolders.slice().sort();
if (JSON.stringify(actualFolders) !== JSON.stringify(sortedExpectedFolders)) {
  fail("extension locale folders mismatch expected=" +
    JSON.stringify(sortedExpectedFolders) + " actual=" + JSON.stringify(actualFolders));
}
const extensionCatalogs = {};
let extensionBaseKeys = null;
for (const folder of expectedFolders) {
  let messages;
  try {
    messages = JSON.parse(read("_locales/" + folder + "/messages.json"));
  } catch (error) {
    fail("invalid extension locale file _locales/" + folder + "/messages.json: " + error.message);
  }
  if (!messages || typeof messages !== "object" || Array.isArray(messages)) {
    fail("extension locale _locales/" + folder + "/messages.json must be an object");
  }
  const keys = Object.keys(messages).sort();
  if (keys.length === 0) fail("extension locale catalog is empty: " + folder);
  extensionCatalogs[folder] = messages;
  if (extensionBaseKeys === null) {
    extensionBaseKeys = keys;
  } else if (JSON.stringify(keys) !== JSON.stringify(extensionBaseKeys)) {
    const missing = extensionBaseKeys.filter((key) => !keys.includes(key));
    const extra = keys.filter((key) => !extensionBaseKeys.includes(key));
    fail("extension locale key parity mismatch for " + folder +
      " missing=" + JSON.stringify(missing) + " extra=" + JSON.stringify(extra));
  }
}
for (const folder of expectedFolders) {
  const messages = extensionCatalogs[folder];
  for (const key of extensionBaseKeys) {
    const entry = messages[key];
    if (!entry || typeof entry !== "object" ||
        typeof entry.message !== "string" || !entry.message.trim()) {
      fail("blank extension locale string " + folder + ":" + key);
    }
  }
}
const backgroundSource = read("background.js");
for (const match of backgroundSource.matchAll(/i18nMessage\("([^"]+)"/g)) {
  if (!extensionBaseKeys.includes(match[1])) {
    fail("background.js uses unknown extension locale key " + match[1]);
  }
}
for (const page of htmlPages) {
  const html = read(page);
  for (const match of html.matchAll(/data-i18n="([^"]+)"/g)) {
    if (!extensionBaseKeys.includes(match[1])) {
      fail(page + " uses unknown extension locale key " + match[1]);
    }
  }
}
NODE

# Every shipped JavaScript file must parse.
while IFS= read -r -d '' file; do
  node --check "$file" || fail "JavaScript syntax error in ${file#"$root"/}"
done < <(find "$botplugin" -type f -name '*.js' -print0 | LC_ALL=C sort -z)

out_parent=$(dirname "$out")
mkdir -p "$out_parent" "$out"
out=$(cd "$out" && pwd)
stage=$(mktemp -d "$out/.stage.XXXXXXXX")
trap 'rm -rf -- "$stage"' EXIT
mkdir -p "$stage/firefox" "$stage/brave"
cp -R "$botplugin"/. "$stage/brave/"
cp -R "$botplugin"/. "$stage/firefox/"
rm -f "$stage/brave/README.md" "$stage/firefox/README.md"

# Firefox MV3 uses a background event page with classic scripts instead of a
# service worker. Keep the scripts in load order; background.js only calls
# importScripts when that function exists.
MANIFEST="$botplugin/manifest.json" OUT_MANIFEST="$stage/firefox/manifest.json" node <<'NODE'
const fs = require("fs");
const manifest = JSON.parse(fs.readFileSync(process.env.MANIFEST, "utf8"));
manifest.background = {
  scripts: [
    "free-providers.js",
    "llm-router.js",
    "office/00_core.js",
    "office/background.js",
    "background.js"
  ]
};
manifest.browser_specific_settings = {
  gecko: {
    id: "general-bots-botplugin@generalbots.org",
    strict_min_version: "115.0"
  }
};
fs.writeFileSync(process.env.OUT_MANIFEST, JSON.stringify(manifest, null, 2) + "\n");
NODE

validate_built_dir() {
  local dir=$1
  DIR="$dir" node <<'NODE'
const fs = require("fs");
const path = require("path");
const dir = process.env.DIR;
const manifestPath = path.join(dir, "manifest.json");
const manifest = JSON.parse(fs.readFileSync(manifestPath, "utf8"));
const fail = (message) => {
  console.error("botplugin package validation failed: " + message);
  process.exit(1);
};
if (manifest.manifest_version !== 3) fail("package manifest is not MV3");
if (manifest.default_locale !== "en") fail("package manifest default_locale must be en");
if ((manifest.permissions || []).includes("clipboardRead")) fail("package requests clipboardRead");
if ((manifest.permissions || []).includes("clipboardWrite")) fail("package requests clipboardWrite");
if ((manifest.host_permissions || []).includes("<all_urls>")) fail("package requests <all_urls>");
for (const folder of ["en", "it", "ru", "pt_BR", "es", "fr", "de", "ja", "ko", "zh_CN"]) {
  if (!fs.existsSync(path.join(dir, "_locales", folder, "messages.json"))) {
    fail("package missing _locales/" + folder + "/messages.json");
  }
}
const refs = [];
const add = (value) => {
  if (Array.isArray(value)) value.forEach(add);
  else if (typeof value === "string" && value) refs.push(value);
};
add(manifest.background && manifest.background.service_worker);
add(manifest.background && manifest.background.scripts);
add(manifest.action && manifest.action.default_popup);
add(manifest.action && manifest.action.default_icon);
add(manifest.options_page);
add(manifest.icons ? Object.values(manifest.icons) : []);
for (const entry of manifest.content_scripts || []) {
  add(entry.js);
  add(entry.css);
}
for (const entry of manifest.web_accessible_resources || []) add(entry.resources);
for (const ref of refs) {
  if (ref.includes("*")) {
    const fullDir = path.join(dir, path.dirname(ref));
    const base = path.basename(ref);
    const prefix = base.split("*")[0];
    const suffix = base.split("*").slice(1).join("*");
    const entries = fs.existsSync(fullDir) ? fs.readdirSync(fullDir) : [];
    if (!entries.some((name) => name.startsWith(prefix) && name.endsWith(suffix))) {
      fail("package manifest glob matches no file: " + ref);
    }
  } else if (!fs.existsSync(path.join(dir, ref))) {
    fail("package manifest references missing file: " + ref);
  }
}
NODE
}
validate_built_dir "$stage/brave"
validate_built_dir "$stage/firefox"

BRAVE_MANIFEST="$stage/brave/manifest.json" FIREFOX_MANIFEST="$stage/firefox/manifest.json" node <<'NODE'
const fs = require("fs");
const assert = require("assert");
const brave = JSON.parse(fs.readFileSync(process.env.BRAVE_MANIFEST, "utf8"));
const firefox = JSON.parse(fs.readFileSync(process.env.FIREFOX_MANIFEST, "utf8"));
assert.strictEqual(brave.manifest_version, 3);
assert.strictEqual(brave.background.service_worker, "background.js");
assert.strictEqual(brave.browser_specific_settings, undefined);
assert.strictEqual(brave.default_locale, "en");
assert.strictEqual(firefox.manifest_version, 3);
assert.strictEqual(firefox.background.service_worker, undefined);
assert.strictEqual(firefox.default_locale, "en");
assert.ok(firefox.background.scripts.includes("office/00_core.js"));
assert.ok(firefox.background.scripts.indexOf("office/background.js") >
  firefox.background.scripts.indexOf("office/00_core.js"));
assert.ok(firefox.background.scripts.indexOf("background.js") >
  firefox.background.scripts.indexOf("office/background.js"));
assert.strictEqual(
  firefox.browser_specific_settings.gecko.id,
  "general-bots-botplugin@generalbots.org"
);
NODE

# Fixed timestamps, sorted file order and normalized modes keep archives
# byte-for-byte deterministic across repeated builds.
find "$stage/brave" "$stage/firefox" -type f -exec chmod 0644 {} +
find "$stage/brave" "$stage/firefox" -exec touch -h -d '1980-01-01 00:00:00 UTC' {} +
package_dir() {
  local dir=$1 archive=$2
  find "$dir" -type f -printf '%P\n' | LC_ALL=C sort | (
    cd "$dir"
    zip -X -D -9 -q "$archive" -@
  )
}
package_dir "$stage/firefox" "$stage/general-bots-botplugin-firefox.xpi"
package_dir "$stage/brave" "$stage/general-bots-botplugin-brave.zip"

# Manifests must live at the archive root and match each browser contract.
unzip -Z1 "$stage/general-bots-botplugin-firefox.xpi" | grep -x 'manifest.json' >/dev/null || fail "Firefox archive missing root manifest.json"
unzip -Z1 "$stage/general-bots-botplugin-brave.zip" | grep -x 'manifest.json' >/dev/null || fail "Brave archive missing root manifest.json"
if unzip -Z1 "$stage/general-bots-botplugin-firefox.xpi" | grep -x 'README.md' >/dev/null; then fail "Firefox archive contains README.md"; fi
if unzip -Z1 "$stage/general-bots-botplugin-brave.zip" | grep -x 'README.md' >/dev/null; then fail "Brave archive contains README.md"; fi
unzip -p "$stage/general-bots-botplugin-firefox.xpi" manifest.json | node -e '
  const fs = require("fs");
  const m = JSON.parse(fs.readFileSync(0, "utf8"));
  if (m.background.service_worker) process.exit(1);
  if (!m.background.scripts || !m.background.scripts.includes("background.js")) process.exit(1);
  if (!m.browser_specific_settings || m.browser_specific_settings.gecko.id !== "general-bots-botplugin@generalbots.org") process.exit(1);
' || fail "Firefox archive manifest contract failed"
unzip -p "$stage/general-bots-botplugin-brave.zip" manifest.json | node -e '
  const fs = require("fs");
  const m = JSON.parse(fs.readFileSync(0, "utf8"));
  if (m.background.service_worker !== "background.js") process.exit(1);
  if (m.browser_specific_settings !== undefined) process.exit(1);
' || fail "Brave archive manifest contract failed"
unzip -p "$stage/general-bots-botplugin-firefox.xpi" background.js |
  grep -F 'typeof importScripts === "function"' >/dev/null || fail "Firefox background.js lost importScripts guard"

rm -f "$out/general-bots-botplugin-firefox.xpi" \
  "$out/general-bots-botplugin-brave.zip" \
  "$out/SHA256SUMS"
mv "$stage/general-bots-botplugin-firefox.xpi" \
  "$stage/general-bots-botplugin-brave.zip" "$out/"
(
  cd "$out"
  sha256sum \
    general-bots-botplugin-firefox.xpi \
    general-bots-botplugin-brave.zip > SHA256SUMS
  sha256sum -c SHA256SUMS >/dev/null
)
echo "BotPlugin packages written to $out"
cat "$out/SHA256SUMS"
