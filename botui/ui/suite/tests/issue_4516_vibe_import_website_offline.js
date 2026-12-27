#!/usr/bin/env node
"use strict";

/*
 * #4516 — Import/GitHub Website Run/Deploy must treat the cloned checkout as
 * git-backed and deploy committed HEAD (never uncommitted workspace edits),
 * keeping Run on the test twin and production behind the deploy stamp.
 *
 * Boots the shipped New Project form with the mini DOM for the Website
 * Import/GitHub submissions and audits the Rust contract that owns the
 * git-backed checkout, publish and revision paths. No server, browser, DB or
 * cargo.
 *
 * Run: node botui/ui/suite/tests/issue_4516_vibe_import_website_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const SUITE = path.resolve(__dirname, "..");
const ROOT = path.resolve(__dirname, "../../../..");
const MINI = path.join(SUITE, "vibe", "vibe-new-project.js");
let passed = 0;

function check(condition, label) {
  assert.ok(condition, label);
  passed += 1;
}

function read(rel) {
  return fs.readFileSync(path.join(ROOT, rel), "utf8");
}

function flush(rounds) {
  let chain = Promise.resolve();
  for (let i = 0; i < (rounds || 12); i += 1) chain = chain.then(() => Promise.resolve());
  return chain;
}

function bootNewProject() {
  const document = createDocument();
  const modal = document.createElement("div");
  modal.id = "vibeNewProjectModal";
  document.body.appendChild(modal);
  const calls = [];
  const sandbox = {
    console: console,
    document: document,
    Promise: Promise,
    JSON: JSON,
    Math: Math,
    Date: Date,
    Object: Object,
    Array: Array,
    String: String,
    Number: Number,
    RegExp: RegExp,
    setTimeout: () => 0,
    clearTimeout: () => {},
    location: { search: "" },
    scrollX: 0,
    scrollY: 0,
    gbT: (key, fallback, params) => {
      let text = fallback === undefined ? key : String(fallback);
      Object.keys(params || {}).forEach((name) => {
        text = text.replace(
          new RegExp("\\{\\s*\\$?\\s*" + name + "\\s*\\}", "g"),
          String(params[name])
        );
      });
      return text;
    },
    CustomEvent: function (type, init) {
      this.type = type;
      this.detail = init && init.detail;
    },
    vibeAuthFetch: (url, options) => {
      calls.push({
        url: url,
        options: options || {},
        body: options && typeof options.body === "string" ? JSON.parse(options.body) : null,
      });
      return Promise.resolve({
        ok: true,
        status: 200,
        json: () => Promise.resolve({ success: true, project: { id: "p-4516" } }),
      });
    },
  };
  sandbox.window = sandbox;
  vm.createContext(sandbox);
  vm.runInContext(fs.readFileSync(MINI, "utf8"), sandbox, { filename: "vibe-new-project.js" });
  sandbox.VibeNewProject.open();
  return { sandbox: sandbox, document: document, calls: calls };
}

function pickRadio(document, name, value) {
  const input = document.querySelector('input[name="' + name + '"][value="' + value + '"]');
  check(!!input, "radio " + name + "=" + value + " exists");
  input.checked = true;
  input.dispatchEvent({ type: "change", target: input });
  return input;
}

async function submitWebsite(source) {
  const ctx = bootNewProject();
  const document = ctx.document;
  document.querySelector('.vibe-np-kind[data-kind="1"]').click();
  const revisionHint = document.getElementById("vnpWebsiteRevisionHint");
  check(!!revisionHint && /committed revision/i.test(revisionHint.textContent),
    source + ": Website explains that Run/Deploy use committed revisions");
  const name = document.getElementById("vnpName");
  name.value = "features-website-4516";
  name.dispatchEvent({ type: "input", target: name });
  pickRadio(document, "vnp-source", source);
  const url = document.getElementById("vnpCloneUrl");
  check(!!url, source + ": Website repository URL field appears");
  url.value = "https://github.com/generalbots/features-website.git";
  url.dispatchEvent({ type: "input", target: url });
  const root = document.getElementById("vnpPublishRoot");
  root.value = "site";
  root.dispatchEvent({ type: "input", target: root });
  const framework = document.getElementById("vnpFramework");
  const selected = framework && framework.querySelector("option[selected]");
  check(!!selected && selected.getAttribute("value") === "htmx",
    source + ": Website keeps the htmx framework");
  document.getElementById("vnpCreateBtn").click();
  await flush();
  const create = ctx.calls.find((call) => call.url === "/api/vibe/projects");
  check(!!create, source + ": Website Create posts /api/vibe/projects");
  check(create.body.project_type === "website", source + ": project_type is website");
  check(create.body.source_control === source, source + ": source_control matches selection");
  check(create.body.clone_url === url.value, source + ": clone_url is submitted");
  check(create.body.framework === "htmx", source + ": framework htmx is submitted");
  check(create.body.payload && create.body.payload.publish_root === "site",
    source + ": publish_root is submitted");
}

function checkBackendContract() {
  const deploy = read("botserver/crates/botvibe/src/deploy_source.rs");
  check(deploy.indexOf("pub fn is_git_backed(source_control: &str) -> bool") !== -1,
    "deploy_source exposes the shared git-backed classifier");
  check(deploy.indexOf('matches!(source_control, "git" | "github" | "import")') !== -1,
    "git, github and import are classified as git-backed");
  const materializeStart = deploy.indexOf("pub fn materialize_files(");
  const fallbackStart = deploy.indexOf("fn fallback_files(");
  const materialize = deploy.slice(materializeStart, fallbackStart);
  check(materializeStart !== -1 && fallbackStart > materializeStart,
    "materialize_files section can be isolated");
  check(materialize.indexOf("if !is_git_backed(&project.source_control)") !== -1,
    "only native mode enters the workspace fallback");
  check(materialize.indexOf('fallback_files(project, "native mode")') !== -1,
    "native-mode fallback stays intact");
  check(materialize.indexOf('fallback_files(project, "no commits yet")') === -1 &&
    materialize.indexOf('fallback_files(project, "empty tree")') === -1,
    "git-backed deploys never fall back to uncommitted workspace files");
  check(materialize.indexOf("has no commits to deploy") !== -1,
    "unborn HEAD is rejected with an actionable error");
  check(materialize.indexOf("has an empty committed tree") !== -1,
    "empty committed tree is rejected instead of shipping the workspace");
  check(materialize.indexOf('["archive", "--format=tar", &revision]') !== -1,
    "payload materializes the committed revision via git archive");
  check(deploy.indexOf('git_run(&cwd, &["rev-parse", "HEAD"])') !== -1,
    "default deploy revision resolves HEAD");

  const flow = read("botserver/crates/botvibe/src/publish/publish_flow.rs");
  check(flow.indexOf("if crate::deploy_source::is_git_backed(&project.source_control)") !== -1,
    "website publish resolves deploy_rev for import/github");
  check(flow.indexOf("deploy_revision(project, deploy_rev.as_deref())?") !== -1,
    "website publish keeps explicit deploy_rev support");
  check(flow.indexOf("site_env == crate::site_env::SiteEnv::Production") !== -1,
    "production website deploy stages through the test twin");
  check(flow.indexOf("promote_site_test_to_prod(") !== -1,
    "production promotion only runs from the staged test twin");

  const entry = read("botserver/crates/botvibe/src/publish/publish_entry.rs");
  check(entry.indexOf("requested_production && approved") !== -1,
    "production is gated by the server-side Deploy stamp");
  check(entry.indexOf("Some(crate::site_env::SiteEnv::Test)") !== -1,
    "unapproved requests still target the test twin");

  const preview = read("botserver/crates/botvibe/src/projects_api/workspace_preview.rs");
  check(preview.indexOf('"project_id": project.id.to_string(), "env": "test"') !== -1,
    "Website Run always asks publish for env test");
  check(preview.indexOf("crate::publish::do_publish(args, registry.pool().clone()).await") !== -1,
    "Website Run reuses the website publish path");

  const collect = read("botserver/crates/botvibe/src/publish/collect.rs");
  const probeStart = collect.indexOf("pub(crate) fn probe_workspace_files(");
  const probeGuard = collect.slice(probeStart, collect.indexOf("let publish_root =", probeStart));
  check(probeStart !== -1 &&
    probeGuard.indexOf("crate::deploy_source::is_git_backed(&project.source_control)") !== -1 &&
    probeGuard.indexOf("return Ok(Vec::new());") !== -1,
    "website Run probe skips the dirty worktree for git-backed projects");
  const workspaceFiles = read("botserver/crates/botvibe/src/projects_api/workspace_files.rs");
  const seedStart = workspaceFiles.indexOf(
    "if files.is_empty() && crate::scaffold::vibe_owns_workspace"
  );
  const seedEnd = workspaceFiles.indexOf("let key = workspace_key(&project);", seedStart);
  const seedGuard = seedStart !== -1 && seedEnd > seedStart
    ? workspaceFiles.slice(seedStart, seedEnd)
    : "";
  check(seedGuard.indexOf("!crate::deploy_source::is_git_backed(&project.source_control)") !== -1,
    "git-backed websites never receive starter seeding on Run");

  const gitMode = read("botserver/crates/botvibe/src/git_mode.rs");
  check(gitMode.indexOf('project.source_control != "github" && project.source_control != "import"') !== -1,
    "ensure_github_clone handles github and import");
  check(gitMode.indexOf("clone_helpers::adopt_clone(&tmp, &cwd)?;") !== -1,
    "clone materializes a real .git checkout in the workspace");
  check(gitMode.indexOf("import_into_internal(project, &cwd).await?;") !== -1,
    "import pushes the checkout into internal ALM before Run/Deploy");

  const gitImport = read("botserver/crates/botvibe/src/git_mode_import.rs");
  check(gitImport.indexOf("pub(super) async fn import_into_internal") !== -1 &&
    gitImport.indexOf('"remote".to_string(),') !== -1,
    "import helper rewires origin to the internal repository");
}

async function main() {
  await submitWebsite("import");
  await submitWebsite("github");
  checkBackendContract();
  console.log("issue_4516_vibe_import_website_offline: " + passed + " checks passed");
}

main().catch((error) => {
  console.error(error && error.stack ? error.stack : error);
  process.exit(1);
});
