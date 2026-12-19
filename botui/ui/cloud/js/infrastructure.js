(function () {
  "use strict";
  function t(key, fallback) {
    return window.gbT ? window.gbT(key, fallback) : fallback;
  }
  function escapeHtml(value) {
    return String(value == null ? "" : value).replace(/[&<>"']/g, function (c) {
      return { "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c];
    });
  }
  async function fetchJson(url, options) {
    const init = Object.assign(
      { credentials: "same-origin", headers: { Accept: "application/json" } },
      options || {}
    );
    if (init.body) {
      init.headers = Object.assign({}, init.headers, { "Content-Type": "application/json" });
    }
    const response = await fetch(url, init);
    if (!response.ok) {
      let message = String(response.status);
      try {
        const body = await response.json();
        if (body && body.error) message = body.error;
      } catch (_) {
        /* keep status text */
      }
      throw new Error(message);
    }
    return response.json();
  }
  const ROLE_OPTIONS = [
    "gateway", "realtime", "office", "agents", "inference",
    "vibe", "vibe-host", "mail", "scheduler", "integrations",
  ];
  async function render() {
    const root = document.getElementById("infra-root");
    if (!root) return;
    try {
      const [cluster, runtime] = await Promise.all([
        fetchJson("/api/scale/cluster"),
        fetchJson("/api/scale/runtime"),
      ]);
      const machines = cluster.machines || {};
      const roles = (cluster.roles || []).map(escapeHtml).join(", ") || t("scale-infra-none", "none");
      const records = Array.isArray(cluster.records) ? cluster.records : [];
      let rows = "";
      if (records.length === 0) {
        rows = '<p>' + escapeHtml(t("scale-infra-empty", "No machines enrolled; local all-role mode.")) + '</p>';
      } else {
        rows = '<table><thead><tr><th>Machine</th><th>State</th><th>Organization</th><th>Generation</th><th></th></tr></thead><tbody>';
        records.forEach(function (record) {
          const id = escapeHtml(record.machine_id);
          const gen = escapeHtml(String(record.enrollment_generation || 1));
          rows +=
            '<tr data-machine="' + id + '" data-generation="' + gen + '">' +
            '<td>' + escapeHtml(record.name) + ' (' + id + ')</td>' +
            '<td>' + escapeHtml(record.state) + '</td>' +
            '<td>' + escapeHtml(record.organization_id) + '</td>' +
            '<td>' + gen + '</td>' +
            '<td><button type="button" class="btn btn-sm infra-drain" data-machine="' + id + '" data-drain="' + (record.drain ? "false" : "true") + '">' +
            escapeHtml(record.drain ? t("scale-infra-rejoin", "Rejoin") : t("scale-infra-drain-action", "Drain")) +
            '</button></td></tr>';
        });
        rows += '</tbody></table>';
      }
      const options = ROLE_OPTIONS.map(function (role) {
        return '<option value="' + escapeHtml(role) + '">' + escapeHtml(role) + '</option>';
      }).join("");
      root.innerHTML =
        '<section><h2>' + escapeHtml(t("scale-infra-cluster", "Cluster overview")) + '</h2>' +
        '<p>' + escapeHtml(t("scale-infra-role", "Replica role")) + ': <strong>' + escapeHtml(runtime.role) + '</strong></p>' +
        '<p>' + escapeHtml(t("scale-infra-draining", "Draining")) + ': <strong>' + (runtime.draining ? "true" : "false") + '</strong></p>' +
        '<p>' + escapeHtml(t("scale-infra-machines", "Machines")) + ': ' + escapeHtml(String(machines.total || 0)) +
        ' (' + escapeHtml(t("scale-infra-ready", "ready")) + ': ' + escapeHtml(String(machines.ready || 0)) +
        ', ' + escapeHtml(t("scale-infra-stale", "stale")) + ': ' + escapeHtml(String(machines.stale || 0)) + ')</p>' +
        '<p>' + escapeHtml(t("scale-infra-queued", "Queued jobs")) + ': ' + escapeHtml(String(cluster.queued_jobs || 0)) + '</p>' +
        '<p>' + escapeHtml(t("scale-infra-capabilities", "Local capabilities")) + ': ' + roles + '</p>' +
        '<div id="infra-machines">' + rows + '</div></section>' +
        '<section><h2>' + escapeHtml(t("scale-infra-enroll", "Enroll a machine")) + '</h2>' +
        '<p>' + escapeHtml(t("scale-infra-enroll-help", "Add another machine from a role executable with a short-lived enrollment token. The machine registers outbound and reports heartbeat, version and capacity.")) + '</p>' +
        '<button type="button" class="btn btn-sm" id="infra-token">' + escapeHtml(t("scale-infra-enroll-token", "Create enrollment token")) + '</button>' +
        '<pre id="infra-token-output" aria-live="polite"></pre>' +
        '<form id="infra-assign-form"><label>Machine <input name="machine_id" required></label> ' +
        '<label>Role <select name="role">' + options + '</select></label> ' +
        '<label>Replicas <input name="desired_replicas" type="number" min="0" value="1"></label> ' +
        '<label>Generation <input name="expected_generation" type="number" min="1" value="1"></label> ' +
        '<button type="submit" class="btn btn-sm">' + escapeHtml(t("scale-infra-assign", "Apply assignment")) + '</button></form>' +
        '<p id="infra-status" aria-live="polite"></p></section>' +
        '<section><h2>' + escapeHtml(t("scale-infra-edge-title", "Caddy edge topology")) + '</h2>' +
        '<p>' + escapeHtml(t("scale-infra-edge-help", "Render a drain-aware Caddyfile from the active role assignments. It uses round-robin upstreams without sticky sessions and probes readiness endpoints.")) + '</p>' +
        '<form id="infra-edge-form"><label>Domain <input name="domain" value="example.com" required></label> ' +
        '<button type="submit" class="btn btn-sm">' + escapeHtml(t("scale-infra-edge-render", "Render Caddyfile")) + '</button></form>' +
        '<pre id="infra-edge-output" aria-live="polite"></pre>' +
        '<p id="infra-edge-status" aria-live="polite"></p></section>';
      wire(root);
    } catch (error) {
      root.innerHTML = '<p role="alert">' + escapeHtml(t("scale-infra-error", "Could not load infrastructure status")) + ' (' + escapeHtml(error.message) + ')</p>';
    }
  }
  function setStatus(root, text) {
    const status = root.querySelector("#infra-status");
    if (status) status.textContent = text;
  }
  function wire(root) {
    const tokenButton = root.querySelector("#infra-token");
    if (tokenButton) {
      tokenButton.addEventListener("click", async function () {
        try {
          const created = await fetchJson("/api/scale/enrollment-tokens", {
            method: "POST",
            body: JSON.stringify({ expires_in_seconds: 3600 }),
          });
          const output = root.querySelector("#infra-token-output");
          if (output) {
            output.textContent =
              created.token + "\n" + t("scale-infra-token-hint", "Single-use token; expires at ") +
              new Date(created.expires_at_ms).toISOString();
          }
          setStatus(root, t("scale-infra-token-created", "Enrollment token created"));
        } catch (error) {
          setStatus(root, t("scale-infra-error", "Could not load infrastructure status") + ": " + error.message);
        }
      });
    }
    root.querySelectorAll(".infra-drain").forEach(function (button) {
      button.addEventListener("click", async function () {
        const machineId = button.getAttribute("data-machine");
        const drain = button.getAttribute("data-drain") === "true";
        try {
          await fetchJson("/api/scale/machines/" + encodeURIComponent(machineId) + "/drain", {
            method: "POST",
            body: JSON.stringify({ drain: drain }),
          });
          await render();
        } catch (error) {
          setStatus(root, error.message);
        }
      });
    });
    const edgeForm = root.querySelector("#infra-edge-form");
    if (edgeForm) {
      edgeForm.addEventListener("submit", async function (event) {
        event.preventDefault();
        const data = new FormData(edgeForm);
        const domain = String(data.get("domain") || "").trim();
        const output = root.querySelector("#infra-edge-output");
        const status = root.querySelector("#infra-edge-status");
        try {
          const result = await fetchJson(
            "/api/scale/edge/caddyfile?domain=" + encodeURIComponent(domain)
          );
          if (output) output.textContent = result.caddyfile || "";
          if (status) {
            status.textContent =
              t("scale-infra-edge-ready", "Edge topology rendered") +
              (result.failover_headroom
                ? " — " + t("scale-infra-edge-ha", "multi-replica failover headroom available")
                : " — " + t("scale-infra-edge-single", "single replica: add another gateway/realtime machine for failover"));
          }
        } catch (error) {
          if (status) status.textContent = error.message;
        }
      });
    }
    const form = root.querySelector("#infra-assign-form");
    if (form) {
      form.addEventListener("submit", async function (event) {
        event.preventDefault();
        const data = new FormData(form);
        const machineId = String(data.get("machine_id") || "").trim();
        try {
          const result = await fetchJson(
            "/api/scale/machines/" + encodeURIComponent(machineId) + "/assignments",
            {
              method: "POST",
              body: JSON.stringify({
                role: data.get("role"),
                desired_replicas: Number(data.get("desired_replicas") || 0),
                expected_generation: Number(data.get("expected_generation") || 1),
              }),
            }
          );
          setStatus(
            root,
            t("scale-infra-assigned", "Assignment applied") +
              (result.preview && result.preview.warning ? " — " + result.preview.warning : "")
          );
          await render();
        } catch (error) {
          setStatus(root, error.message);
        }
      });
    }
  }
  document.addEventListener("DOMContentLoaded", function () {
    const button = document.getElementById("infra-refresh");
    if (button) button.addEventListener("click", render);
    render();
  });
})();
