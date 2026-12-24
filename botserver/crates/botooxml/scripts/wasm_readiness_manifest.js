"use strict";

const { parseToml } = require("./wasm_readiness_toml.js");

function loadToml(fs, fail, filePath) {
  let text;
  try {
    text = fs.readFileSync(filePath, "utf8");
  } catch (error) {
    fail(`cannot parse ${filePath}: ${error.message}`);
  }
  try {
    return parseToml(text);
  } catch (error) {
    fail(`cannot parse ${filePath}: ${error.message}`);
  }
}

function resolveLockPackage(fail, packages, spec) {
  const parts = spec.trim().split(/\s+/);
  const name = parts[0];
  const version = parts.length > 1 ? parts[1] : null;
  let candidates = packages.get(name) || [];
  if (version !== null) {
    candidates = candidates.filter((entry) => entry.version === version);
  }
  if (candidates.length !== 1) {
    fail(`cannot resolve locked dependency ${JSON.stringify(spec)} (${candidates.length} matches)`);
  }
  return candidates[0];
}

function checkManifestContract(ctx) {
  const { fs, path, ROOT, CRATE, SRC, fail, isObject, isFile, relativePath, arraysEqual } = ctx;
  const rootManifest = loadToml(fs, fail, path.join(ROOT, "Cargo.toml"));
  const crateManifest = loadToml(fs, fail, path.join(CRATE, "Cargo.toml"));

  const workspace = isObject(rootManifest.workspace) ? rootManifest.workspace : {};
  const workspaceDeps = isObject(workspace.dependencies) ? workspace.dependencies : {};
  const workspaceFlate2 = workspaceDeps.flate2;
  if (!isObject(workspaceFlate2)) {
    fail("workspace.dependencies.flate2 must be a pinned table, not a version string");
  }
  if (workspaceFlate2.version !== "1.0") {
    fail("workspace flate2 must keep the 1.0 requirement pinned by Cargo.lock");
  }
  if (workspaceFlate2["default-features"] !== false) {
    fail("workspace flate2 must set default-features = false");
  }
  if (!arraysEqual(workspaceFlate2.features, ["miniz_oxide"])) {
    fail(
      "workspace flate2 must enable only the explicit pure-Rust " +
      "`miniz_oxide` backend",
    );
  }

  const crateDeps = isObject(crateManifest.dependencies) ? crateManifest.dependencies : {};
  const crateDepNames = Object.keys(crateDeps);
  if (!(crateDepNames.length === 1 && crateDepNames[0] === "flate2")) {
    fail(
      "botooxml production dependencies must be only flate2, found " +
      `[${crateDepNames.sort().map((name) => `'${name}'`).join(", ")}]`,
    );
  }
  const crateFlate2 = crateDeps.flate2;
  if (!isObject(crateFlate2) || crateFlate2.workspace !== true) {
    fail("botooxml flate2 must inherit the workspace pure-Rust pin");
  }
  if (!arraysEqual(crateFlate2.features, ["miniz_oxide"])) {
    fail("botooxml flate2 must explicitly request the miniz_oxide feature");
  }
  if (Object.keys(crateManifest).some((key) => key === "target" || key.startsWith("target."))) {
    fail("botooxml must not have target-specific dependency tables");
  }
  const crateFeatures = isObject(crateManifest.features) ? crateManifest.features : {};
  const defaultFeatures = Object.prototype.hasOwnProperty.call(crateFeatures, "default")
    ? crateFeatures.default
    : [];
  if (!arraysEqual(defaultFeatures, [])) {
    fail("botooxml default feature set must stay empty for the lib-only wasm build");
  }
  const crateLib = isObject(crateManifest.lib) ? crateManifest.lib : {};
  const crateTypes = Object.prototype.hasOwnProperty.call(crateLib, "crate-type")
    ? crateLib["crate-type"]
    : ["rlib"];
  if (!arraysEqual(crateTypes, ["rlib", "cdylib"])) {
    fail("botooxml lib crate-type must be exactly ['rlib', 'cdylib'] for normal lib + wasm ABI");
  }
  if (!isFile(path.join(SRC, "wasm.rs"))) {
    fail("cdylib crate type requires the target-gated src/wasm.rs ABI module");
  }

  const lock = loadToml(fs, fail, path.join(ROOT, "Cargo.lock"));
  const packageList = Array.isArray(lock.package) ? lock.package : [];
  const byName = new Map();
  for (const pkg of packageList) {
    if (!isObject(pkg)) continue;
    const name = typeof pkg.name === "string" ? pkg.name : "";
    if (!byName.has(name)) byName.set(name, []);
    byName.get(name).push(pkg);
  }

  const botooxml = byName.get("botooxml") || [];
  if (botooxml.length !== 1) {
    fail(`expected one locked botooxml package, found ${botooxml.length}`);
  }
  const botooxmlDeps = Array.isArray(botooxml[0].dependencies)
    ? botooxml[0].dependencies
    : [];
  if (!arraysEqual(botooxmlDeps, ["flate2"])) {
    fail(
      "locked botooxml dependencies must be exactly ['flate2'], " +
      `found [${botooxmlDeps.map((dep) => `'${dep}'`).join(", ")}]`,
    );
  }

  const reachable = new Map();
  const pending = [botooxml[0]];
  while (pending.length > 0) {
    const pkg = pending.pop();
    const key = `${pkg.name} ${pkg.version}`;
    if (reachable.has(key)) continue;
    reachable.set(key, pkg);
    const deps = Array.isArray(pkg.dependencies) ? pkg.dependencies : [];
    for (const spec of deps) {
      pending.push(resolveLockPackage(fail, byName, spec));
    }
  }

  const reachableNames = new Set(
    Array.from(reachable.values(), (pkg) => (typeof pkg.name === "string" ? pkg.name : "")),
  );
  for (const required of ["botooxml", "flate2", "crc32fast", "miniz_oxide"]) {
    if (!reachableNames.has(required)) {
      fail(`locked botooxml graph is missing required pure-Rust package ${required}`);
    }
  }
  const forbiddenPrefixes = [
    "libz-sys",
    "libz-ng-sys",
    "libz-rs-sys",
    "wasm-bindgen",
    "zlib-sys",
  ];
  for (const name of Array.from(reachableNames).sort()) {
    if (forbiddenPrefixes.some((prefix) => name.startsWith(prefix))) {
      fail(`locked botooxml graph reaches forbidden native/bridge package ${name}`);
    }
  }

  return [relativePath(ROOT, CRATE), Array.from(reachableNames).sort()];
}

module.exports = { loadToml, checkManifestContract };
