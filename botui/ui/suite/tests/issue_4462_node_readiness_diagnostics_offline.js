"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const http = require("node:http");
const net = require("node:net");
const path = require("node:path");
const { spawn } = require("node:child_process");

const root = path.resolve(__dirname, "../../../..");
const probeSource = fs.readFileSync(path.join(root,
  "botserver/crates/botvibe/src/vm_incus/probe_scripts.rs"), "utf8");
const healthSource = fs.readFileSync(path.join(root,
  "botserver/crates/botvibe/src/vm_incus/run_health.rs"), "utf8");
const deploySource = fs.readFileSync(path.join(root,
  "botserver/crates/botvibe/src/vm_incus/run_deploy.rs"), "utf8");
const match = probeSource.match(/HEALTH_PROBE_JS: &str = r#"([\s\S]*?)"#;/);
assert.ok(match, "extracts the exact Node probe used in the VM");
const probe = match[1];

function runProbe(port, attempts) {
  return new Promise((resolve, reject) => {
    const child = spawn(process.execPath,
      ["-e", probe, "readiness", String(attempts), String(port)]);
    const timer = setTimeout(() => {
      child.kill("SIGKILL");
      reject(new Error("Node readiness probe exceeded offline test timeout"));
    }, 5000);
    child.once("error", error => { clearTimeout(timer); reject(error); });
    child.once("exit", code => { clearTimeout(timer); resolve(code); });
  });
}

async function main() {
  const server = http.createServer((_request, response) => response.writeHead(204).end());
  await new Promise(resolve => server.listen(0, "127.0.0.1", resolve));
  const port = server.address().port;
  try {
    assert.equal(await runProbe(port, 2), 0, "Node probe accepts a live HTTP service");
  } finally {
    await new Promise(resolve => server.close(resolve));
  }

  const unused = net.createServer();
  await new Promise(resolve => unused.listen(0, "127.0.0.1", resolve));
  const closedPort = unused.address().port;
  await new Promise(resolve => unused.close(resolve));
  assert.equal(await runProbe(closedPort, 1), 1, "Node probe rejects a closed service port");

  assert.match(healthSource, /journalctl[\s\S]*?"12"[\s\S]*?"--no-pager"/,
    "failure diagnostics read only a bounded service journal tail");
  assert.match(healthSource, /sanitize_message\(&output\.stdout\)[\s\S]*?chars\(\)\.take\(1200\)/,
    "journal text is sanitized and capped before logging");
  assert.match(deploySource,
    /run_service_failure_diagnostic\(name\)[\s\S]*?phase=readiness probe failed/,
    "failed readiness reports the service diagnostic in server logs");
  console.log("#4462 Node readiness probe and bounded diagnostics: PASS");
}

main().catch(error => {
  console.error(error);
  process.exitCode = 1;
});
