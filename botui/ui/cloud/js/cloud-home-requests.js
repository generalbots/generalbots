/* #4236 — read the selected workspace's request summaries on demand. */
(function () {
  "use strict";
  var panel = document.getElementById("home-quotes");
  if (!panel) return;
  var button = panel.querySelector("button");
  var output = document.getElementById("home-quotes-result");
  var generation = 0;
  var statuses = new Map([
    ["submitted", ["submitted", "Submitted. The provider will review your requirements."]],
    ["in_review", ["in-review", "In review. The provider may contact you for details."]],
    ["quoted", ["quoted", "Quoted. Review the terms with your provider before accepting."]],
    ["closed", ["closed", "Closed"]],
    ["withdrawn", ["withdrawn", "Withdrawn"]]
  ]);

  function t(key, fallback) {
    return window.gbT ? window.gbT(key, fallback) : fallback;
  }

  function workspace() {
    var shell = window.GBCloudShell;
    return (shell && shell.getContext && shell.getContext().workspace) || "default";
  }

  function clear() {
    generation++;
    output.textContent = "";
    output.setAttribute("aria-busy", "false");
    button.removeAttribute("aria-disabled");
  }

  async function read(path) {
    var response = await window.cloudFetch(path, { method: "GET", cache: "no-store" });
    if (!response.ok) throw new Error("Request unavailable");
    return response.json();
  }

  function render(rows, org) {
    if (!Array.isArray(rows) || rows.some(function (row) {
      return !row || row.org_id !== org || typeof row.reference !== "string" ||
        !row.reference || typeof row.provider !== "string" || !row.provider;
    })) throw new Error("Invalid request list");
    if (!rows.length) {
      output.textContent = t("cloud-home-quotes-empty", "No Private Cloud requests in this workspace.");
      return;
    }
    var list = document.createElement("ul");
    rows.forEach(function (row) {
      var status = statuses.get(row.status) || ["unknown", "Status unavailable"];
      var item = document.createElement("li");
      item.textContent = row.provider + " · " + row.reference + " — " + t("cloud-home-quotes-" + status[0], status[1]);
      list.appendChild(item);
    });
    output.replaceChildren(list);
  }

  button.addEventListener("click", async function () {
    if (button.getAttribute("aria-disabled") === "true") return;
    var selected = workspace();
    var id = ++generation;
    button.setAttribute("aria-disabled", "true");
    output.setAttribute("aria-busy", "true");
    output.textContent = t("cloud-loading", "Loading…");
    try {
      var orgs = (await read("/api/cloud/organizations")).organizations;
      if (id !== generation || selected !== workspace()) return;
      if (!Array.isArray(orgs)) throw new Error("Workspace unavailable");
      var org = selected === "default" && orgs.length === 1 ? orgs[0].id : selected;
      if (!org || org === "default" || !orgs.some(function (row) { return row.id === org; })) {
        output.textContent = t("cloud-offers-select-org", "Please select or create an organization first.");
        return;
      }
      var data = await read("/api/cloud/organizations/" + encodeURIComponent(org) + "/private-cloud/quote-requests");
      if (id === generation && selected === workspace()) render(data.quote_requests, org);
    } catch (_) {
      if (id === generation && selected === workspace()) {
        output.textContent = t("cloud-home-quotes-error", "Could not load requests. Try again.");
      }
    } finally {
      if (id === generation) {
        button.removeAttribute("aria-disabled");
        output.setAttribute("aria-busy", "false");
        if (selected !== workspace()) clear();
      }
    }
  });
  window.addEventListener("gb:cloud-context-change", clear);
  window.addEventListener("pagehide", clear);
})();
