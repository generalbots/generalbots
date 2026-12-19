use regex::Regex;
use rquickjs::{Context, Runtime};
use serde_json::Value;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

const UI_MODULE: &str = "botui/ui/suite/settings/settings-os-appliance.js";
const RESTORE: &str = "desktop/os/data-protection/extra/usr/local/libexec/gb-data/restore.sh";
const MAX_JOBS: usize = 10_000;

fn summary(total: usize, passed: usize, failed: usize, rc: i32) -> (bool, String, usize) {
    (
        rc == 0 && passed == total && failed == 0,
        format!("TOTAL={total} PASS={passed} FAIL={failed} rc={rc}"),
        total,
    )
}

pub fn run_restore(root: &Path) -> (bool, String, usize) {
    let target = env::var_os("GB_RESTORE_PATH")
        .map(PathBuf::from)
        .unwrap_or_else(|| root.join(RESTORE));
    let src = match fs::read_to_string(&target) {
        Ok(text) => text,
        Err(_) => return summary(1, 0, 1, 1),
    };
    let mut total = 0usize;
    let mut passed = 0usize;
    let mut failed = 0usize;
    let mut check = |condition: bool| {
        total += 1;
        if condition {
            passed += 1;
        } else {
            failed += 1;
        }
    };

    check(true);
    check(Regex::new(r"validate_path_arg\(\)\s*\{").map(|re| re.is_match(&src)).unwrap_or(false));
    check(Regex::new(r#"validate_path_arg\s+"--snapshot""#).map(|re| re.is_match(&src)).unwrap_or(false));
    check(Regex::new(r#"validate_path_arg\s+"--archive""#).map(|re| re.is_match(&src)).unwrap_or(false));

    let validator = src.find("validate_path_arg()").map(|start| {
        let tail = &src[start..];
        let end = tail.find("\n}").unwrap_or(tail.len());
        &tail[..end]
    });
    let validator = validator.unwrap_or("");
    for needle in [
        "*\"'\"*",
        "*'\"'*",
        "*'$'*",
        "*'`'*",
        "*';'*",
        "*'|'*",
        "*'&'*",
        "*$'\\n'*",
    ] {
        check(validator.contains(needle));
    }

    let bash_ok = Command::new("bash")
        .arg("-n")
        .arg(&target)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|status| status.success())
        .unwrap_or(false);
    check(bash_ok);

    let archive = src.find("restore_archive()").map(|start| {
        let tail = &src[start..];
        let end = tail.find("\nmain()").unwrap_or(tail.len());
        &tail[..end]
    });
    let archive = archive.unwrap_or("");
    let snapshot = archive.find("btrfs subvolume snapshot");
    let decrypt = Regex::new(r"gpg[^\n]*\|\s*tar")
        .ok()
        .and_then(|re| re.find(archive));
    check(snapshot.is_some());
    check(decrypt.is_some());
    check(match (snapshot, decrypt) {
        (Some(snapshot), Some(decrypt)) => snapshot < decrypt.start(),
        _ => false,
    });

    summary(total, passed, failed, if failed == 0 { 0 } else { 1 })
}

pub fn run_ui(root: &Path) -> (bool, String, usize) {
    let target = env::var_os("GB_OS_APPLIANCE_JS")
        .map(PathBuf::from)
        .unwrap_or_else(|| root.join(UI_MODULE));
    let source = match fs::read_to_string(&target) {
        Ok(text) => text,
        Err(_) => return summary(1, 0, 1, 1),
    };
    let source_literal = match serde_json::to_string(&source) {
        Ok(literal) => literal,
        Err(_) => return summary(1, 0, 1, 1),
    };
    let runtime = match Runtime::new() {
        Ok(runtime) => runtime,
        Err(_) => return summary(1, 0, 1, 1),
    };
    runtime.set_memory_limit(64 * 1024 * 1024);
    let deadline = Instant::now() + Duration::from_secs(30);
    runtime.set_interrupt_handler(Some(Box::new(move || Instant::now() >= deadline)));
    let context = match Context::full(&runtime) {
        Ok(context) => context,
        Err(_) => return summary(1, 0, 1, 1),
    };
    let setup = format!("globalThis.__SOURCE__ = {source_literal};\n{UI_HARNESS}");
    let failed_start = context.with(|ctx| {
        ctx.eval::<(), _>(setup.as_str())
            .map_err(|error| error.to_string())
    });
    if let Err(error) = failed_start {
        return (false, format!("UI webtest failed to start: {error}"), 0);
    }
    let mut jobs = 0usize;
    while runtime.is_job_pending() {
        if jobs >= MAX_JOBS || Instant::now() >= deadline {
            return (false, "UI webtest exceeded its Promise job budget".to_string(), 0);
        }
        if runtime.execute_pending_job().is_err() {
            return (false, "UI webtest raised an exception in a Promise job".to_string(), 0);
        }
        jobs += 1;
    }
    let result: String = context
        .with(|ctx| ctx.eval::<String, _>("globalThis.__RESULT__ || ''"))
        .unwrap_or_default();
    let parsed: Value = match serde_json::from_str(&result) {
        Ok(value) => value,
        Err(_) => return (false, "UI webtest did not report a result".to_string(), 0),
    };
    let passed = parsed.get("pass").and_then(Value::as_u64).unwrap_or(0) as usize;
    let failed = parsed.get("fail").and_then(Value::as_u64).unwrap_or(0) as usize;
    let total = passed + failed;
    let rc = if failed == 0 && total > 0 { 0 } else { 1 };
    summary(total, passed, failed, rc)
}

const UI_HARNESS: &str = r####"
var FILE = "settings-os-appliance.js";
var FAKE_TOKEN = "fixture-token-2470-abcdef";
var FAKE_SCOPE = "full-archive";
var PASS = 0;
var FAIL = 0;
var FAILED = [];

function check(name, condition, detail) {
  if (condition) {
    PASS++;
  } else {
    FAIL++;
    FAILED.push(name + (detail ? " — " + detail : ""));
  }
}

function finish() {
  globalThis.__RESULT__ = JSON.stringify({ pass: PASS, fail: FAIL, failed: FAILED });
}

var src = globalThis.__SOURCE__;
var calls = [];
var failures = false;
var echoToken = false;

function jsonResponse(ok, payload) {
  return Promise.resolve({
    ok: ok,
    status: ok ? 200 : 503,
    json: function () { return Promise.resolve(payload); }
  });
}

function fetchStub(url, opts) {
  calls.push({ url: url, method: (opts && opts.method) || "GET", body: opts && opts.body });
  if ((opts && opts.method) === "POST") {
    if (failures) {
      return jsonResponse(false, { error: "raw failure " + FAKE_TOKEN });
    }
    return jsonResponse(true, {
      message: echoToken ? ("done with " + FAKE_TOKEN) : "done"
    });
  }
  if (url === "/api/os/data-protection") {
    return jsonResponse(true, {
      reset: { confirmation_token: FAKE_TOKEN },
      export: { contract: { request: { scope: FAKE_SCOPE } } }
    });
  }
  if (url === "/api/os/storage") {
    return jsonResponse(true, { message: "storage ok" });
  }
  return jsonResponse(false, {});
}

function element(id) {
  return {
    id: id,
    value: "",
    disabled: false,
    textContent: "",
    attrs: {},
    listeners: {},
    getAttribute: function (key) {
      return Object.prototype.hasOwnProperty.call(this.attrs, key) ? this.attrs[key] : null;
    },
    setAttribute: function (key, value) { this.attrs[key] = String(value); },
    addEventListener: function (key, fn) {
      if (!this.listeners[key]) this.listeners[key] = [];
      this.listeners[key].push(fn);
    }
  };
}

var ids = [
  "osDataReset", "osDataResetToken", "osDataReason",
  "osDataExportStatus", "osDataSnapshotStatus", "osDataResetStatus",
  "os-data-status-body", "os-storage-reset-status-body", "osCriticalAction"
];
var nodes = {};
ids.forEach(function (id) { nodes[id] = element(id); });

function fireTokenInput() {
  (nodes.osDataResetToken.listeners.input || []).forEach(function (fn) { fn(); });
}

function postsTo(suffix) {
  return calls.filter(function (c) {
    return c.method === "POST" && c.url.indexOf(suffix) !== -1;
  });
}

function postedBody(suffix) {
  var found = postsTo(suffix);
  if (!found.length) return null;
  try { return JSON.parse(found[found.length - 1].body); } catch (e) { return null; }
}

function flush() {
  return new Promise(function (resolve) { setImmediate(resolve); });
}

var win = {
  location: { hash: "" },
  _t: function (key, fallback) {
    if (key === "os-backend-unavailable") return "LOCALIZED: " + fallback;
    return fallback;
  },
  addEventListener: function () {}
};
var doc = {
  readyState: "complete",
  getElementById: function (id) { return nodes[id] || null; },
  addEventListener: function () {},
  dispatchEvent: function () {}
};
var sandbox = {
  window: win,
  document: doc,
  fetch: fetchStub,
  console: { log: function () {} },
  Promise: Promise,
  JSON: JSON,
  localStorage: { getItem: function () { return null; }, setItem: function () {} },
  CustomEvent: function () {}
};

globalThis.console = { log: function () {} };
globalThis.setImmediate = function (fn) { Promise.resolve().then(function () { fn(); }); };

var vm = {
  createContext: function () {},
  runInContext: function (code) {
    globalThis.window = win;
    globalThis.document = doc;
    globalThis.fetch = fetchStub;
    globalThis.localStorage = { getItem: function () { return null; }, setItem: function () {} };
    globalThis.CustomEvent = function () {};
    (0, eval)(code);
  }
};

async function main() {
  vm.createContext(sandbox);
  vm.runInContext(src, sandbox, { filename: FILE });
  var gb = win.GBDataProtection;

  check("module publishes GBDataProtection", !!gb);
  check("module publishes loadOsAppliancePage", typeof win.loadOsAppliancePage === "function");

  await gb.manifest();
  check("export does not POST before a status payload", postsTo("/export").length === 0);
  nodes.osDataReason.value = "";
  await gb.snapshot();
  check("snapshot does not POST without a reason", postsTo("/snapshots").length === 0);

  check("reset button starts disabled", nodes.osDataReset.disabled === true);

  win.loadOsAppliancePage("os-storage-reset");
  await flush();
  await flush();
  check("reset stays disabled after status until exact token typed", nodes.osDataReset.disabled === true);

  nodes.osDataResetToken.value = "wrong-fixture-token";
  fireTokenInput();
  await gb.reset();
  check("no reset POST with a wrong token", postsTo("/reset").length === 0);
  check("reset button stays disabled with a wrong token", nodes.osDataReset.disabled === true);

  nodes.osDataResetToken.value = FAKE_TOKEN;
  fireTokenInput();
  check("reset button enables only on the exact server token", nodes.osDataReset.disabled === false);

  await gb.reset();
  var resetBody = postedBody("/reset");
  check("reset POST carries the exact confirmation token",
    !!resetBody && resetBody.confirmation === FAKE_TOKEN, JSON.stringify(resetBody));

  await gb.manifest();
  var exportBody = postedBody("/export");
  check("export POST uses the manifest scope from the status payload",
    !!exportBody && exportBody.scope === FAKE_SCOPE, JSON.stringify(exportBody));

  nodes.osDataReason.value = "nightly-fixture-reason";
  await gb.snapshot();
  var snapshotBody = postedBody("/snapshots");
  check("snapshot POST carries the reason",
    !!snapshotBody && snapshotBody.reason === "nightly-fixture-reason", JSON.stringify(snapshotBody));

  failures = true;
  await gb.reset();
  var resetStatus = nodes.osDataResetStatus.textContent;
  check("failed reset shows a localized status message", resetStatus.indexOf("LOCALIZED:") === 0, resetStatus);
  check("failed reset never echoes the token", resetStatus.indexOf(FAKE_TOKEN) === -1, resetStatus);
  await gb.manifest();
  var exportStatus = nodes.osDataExportStatus.textContent;
  check("failed export shows a localized status message", exportStatus.indexOf("LOCALIZED:") === 0, exportStatus);
  check("failed export never echoes the token", exportStatus.indexOf(FAKE_TOKEN) === -1, exportStatus);

  failures = false;
  echoToken = true;
  await gb.manifest();
  var echoStatus = nodes.osDataExportStatus.textContent;
  check("a server message echoing the token is redacted", echoStatus.indexOf(FAKE_TOKEN) === -1, echoStatus);

  ["os-storage-reset-status-body", "os-data-status-body", "osDataExportStatus",
    "osDataSnapshotStatus", "osDataResetStatus"].forEach(function (id) {
    check(id + " has role=status", nodes[id].getAttribute("role") === "status",
      String(nodes[id].getAttribute("role")));
    check(id + " has aria-live=polite", nodes[id].getAttribute("aria-live") === "polite",
      String(nodes[id].getAttribute("aria-live")));
  });

  var resetStart = src.indexOf("function requestReset");
  var resetEnd = src.indexOf("\n  }", resetStart);
  var resetFn = src.slice(resetStart, resetEnd >= 0 ? resetEnd : src.length);
  var guardAt = resetFn.indexOf("input.value !== resetToken");
  var postAt = resetFn.indexOf('postJson("/api/os/data-protection/reset"');
  check("reset compares the typed value to the server token",
    guardAt >= 0 && /!resetToken/.test(resetFn));
  check("reset POST is placed after the typed-token gate", guardAt >= 0 && postAt > guardAt);
  check("status role/aria-live are set from JS",
    /setAttribute\("role", "status"\)/.test(src) &&
    /setAttribute\("aria-live", "polite"\)/.test(src));

  var actionSrc = src.slice(src.indexOf("function unavailableMessage"));
  var usedKeys = [];
  var re = /\bt\(\s*"([^"]+)"\s*,\s*"([^"]*)"/g;
  var match;
  while ((match = re.exec(actionSrc)) !== null) usedKeys.push([match[1], match[2]]);
  check("every data-protection i18n key has an English fallback",
    usedKeys.length > 0 && usedKeys.every(function (pair) { return pair[1].length > 0; }),
    JSON.stringify(usedKeys));
  check("os-backend-unavailable carries an English fallback",
    usedKeys.some(function (pair) { return pair[0] === "os-backend-unavailable" && pair[1].length > 0; }));
  check("os-data-not-implemented carries an English fallback",
    usedKeys.some(function (pair) { return pair[0] === "os-data-not-implemented" && pair[1].length > 0; }));

  finish();
}

main().catch(function (e) {
  check("harness ran without an exception", false, String(e));
  finish();
});
"####;
