//! #4464 fixture scenarios: automatic dev-VM cleanup across project selectors and window close.

pub const SOURCE: &str = r###"
h.test("issue_4464 automatic dev VM cleanup", async function () {
  function row(id, env, status, projectId) {
    var item = { id: id, env: env, status: status, project_id: projectId || "A" };
    return item;
  }

  var run = createVibe({
    vms: function () { return { success: true, vms: [row("prod-only", "production", "running")] }; }
  });
  run.switchMain("B");
  await settle();
  assertZeroPosts(run, "production-only");

  run = createVibe({
    withRunContext: true,
    vms: function () { return { success: true, vms: [row("staging-only", "staging", "running")] }; }
  });
  run.switchQuick("B");
  await settle();
  assertZeroPosts(run, "staging-only");

  run = createVibe({
    vms: function () { return { success: true, vms: [row("test-only", "test", "running")] }; }
  });
  run.switchMain("B");
  await settle();
  assertZeroPosts(run, "test-only");

  run = createVibe({
    vms: function () { return { success: true, vms: [{ id: "missing-env", status: "running", project_id: "A" }] }; }
  });
  run.switchMain("B");
  await settle();
  assertZeroPosts(run, "missing env");

  run = createVibe({
    vms: function () { return { success: true, vms: [row("other-project-dev", "development", "running", "B")] }; }
  });
  run.switchMain("B");
  await settle();
  assertZeroPosts(run, "unrelated project row");

  run = createVibe({
    withRunContext: true,
    vms: function () {
      return { success: true, vms: [row("prod-first", "production", "running"), row("dev-mixed", "development", "running"), row("test-third", "test", "running")] };
    }
  });
  run.switchQuick("B");
  await settle();
  assertOnlyDevPost(run, "dev-mixed", "mixed order prod-first");

  run = createVibe({
    vms: function () {
      return { success: true, vms: [row("dev-mixed-second", "development", "running"), row("prod-second", "production", "running")] };
    }
  });
  run.switchMain("B");
  await settle();
  assertOnlyDevPost(run, "dev-mixed-second", "mixed order dev-first");

  run = createVibe({
    vms: function () { return { success: true, vms: [row("", "development", "running")] }; }
  });
  run.switchMain("B");
  await settle();
  assertZeroPosts(run, "missing instance");

  run = createVibe({
    vms: function () { return { success: true, vms: [row("failed-dev", "development", "failed")] }; }
  });
  run.switchMain("B");
  await settle();
  assertZeroPosts(run, "failed development");

  run = createVibe({
    vms: function () { return { success: true, vms: [row("stopped-dev", "development", "stopped")] }; }
  });
  run.switchMain("B");
  await settle();
  assertZeroPosts(run, "stopped development");

  run = createVibe({
    vms: function () {
      return { success: true, vms: [row("dev-ambiguous-a", "development", "running"), row("dev-ambiguous-b", "development", "running")] };
    }
  });
  run.switchMain("B");
  await settle();
  assertZeroPosts(run, "ambiguous development");

  var pendingA = deferred();
  run = createVibe({
    vms: function (pid) {
      if (pid === "A") return pendingA.promise;
      return { success: true, vms: [] };
    }
  });
  run.switchMain("B");
  await settle();
  run.switchMain("A");
  await settle();
  pendingA.resolve({ success: true, vms: [row("dev-stale", "development", "running", "A")] });
  await settle();
  assertZeroPosts(run, "stale A-B-A response");

  var pendingClose = deferred();
  run = createVibe({
    withWindows: true,
    vms: function () { return pendingClose.promise; }
  });
  run.closeVibe();
  run.closeVibe();
  await settle();
  pendingClose.resolve({ success: true, vms: [row("dev-close", "development", "running", "A")] });
  await settle();
  assertOnlyDevPost(run, "dev-close", "duplicate close path");
  run.closeVibe();
  await settle();
  assertOnlyDevPost(run, "dev-close", "duplicate close after success");

  run = createVibe({
    vms: function () { return { success: true, vms: [row("dev-denied", "development", "running", "A")] }; },
    stop: function () { return { success: false, error: "Forbidden" }; }
  });
  run.switchMain("B");
  await settle();
  assertOnlyDevPost(run, "dev-denied", "denied stop");
  var deniedText = run.statusText();
  h.assert(deniedText.indexOf("Alpha") >= 0, "denied stop names workspace: " + deniedText);
  h.assert(deniedText.indexOf("running") >= 0, "denied stop names last known state: " + deniedText);
  h.assert(deniedText.indexOf("Forbidden") >= 0, "denied stop reports reason: " + deniedText);

  run = createVibe({
    vms: function () { return { success: true, vms: [row("dev-transport", "development", "running", "A")] }; },
    stop: function () { return Promise.reject(new Error("network down")); }
  });
  run.switchMain("B");
  await settle();
  assertOnlyDevPost(run, "dev-transport", "transport stop error");
  h.assert(run.statusText().indexOf("Alpha") >= 0, "transport error names workspace: " + run.statusText());
  h.assert(run.statusText().indexOf("running") >= 0, "transport error names state: " + run.statusText());

  run = createVibe({
    vms: function () { return { success: false, error: "VM lookup forbidden" }; }
  });
  run.switchMain("B");
  await settle();
  assertZeroPosts(run, "list success=false");
  h.assert(run.statusText().indexOf("Alpha") >= 0, "list failure names workspace: " + run.statusText());
  h.assert(run.statusText().indexOf("unknown") >= 0, "list failure states unknown: " + run.statusText());

  run = createVibe({
    withRunContext: true,
    vms: function () { return { success: true, vms: [row("dev-confirmed", "development", "running", "A")] }; }
  });
  run.switchQuick("B");
  await settle();
  assertOnlyDevPost(run, "dev-confirmed", "confirmed development stop via quick selector");
  h.assert(run.statusText() === "", "confirmed stop reports no failure: " + run.statusText());

  run = createVibe({
    withWindows: true,
    vms: function () { return { success: true, vms: [row("dev-window-close", "development", "running", "A")] }; }
  });
  run.closeVibe();
  await settle();
  assertOnlyDevPost(run, "dev-window-close", "window manager close path");
});

h.finish();
"###;
