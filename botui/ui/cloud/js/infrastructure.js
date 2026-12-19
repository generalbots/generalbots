(function () {
  "use strict";
  function t(key, fallback) {
    return window.gbT ? window.gbT(key, fallback) : fallback;
  }
  function escapeHtml(value) {
    return String(value == null ? "" : value).replace(/[&<>"']/g, function (c) {
      return { "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" };
    });
  }
  async function fetchJson(url) {
    const response = await fetch(url, { credentials: "same-origin", headers: { Accept: "application/json" } });
    if (!response.ok) throw new Error(String(response.status));
    return response.json();
  }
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
      root.innerHTML =
        '<section><h2>' + escapeHtml(t("scale-infra-cluster", "Cluster overview")) + '</h2>' +
        '<p>' + escapeHtml(t("scale-infra-role", "Replica role")) + ': <strong>' + escapeHtml(runtime.role) + '</strong></p>' +
        '<p>' + escapeHtml(t("scale-infra-draining", "Draining")) + ': <strong>' + (runtime.draining ? "true" : "false") + '</strong></p>' +
        '<p>' + escapeHtml(t("scale-infra-machines", "Machines")) + ': ' + escapeHtml(String(machines.total || 0)) +
        ' (' + escapeHtml(t("scale-infra-ready", "ready")) + ': ' + escapeHtml(String(machines.ready || 0)) + ')</p>' +
        '<p>' + escapeHtml(t("scale-infra-capabilities", "Local capabilities")) + ': ' + roles + '</p></section>' +
        '<section><h2>' + escapeHtml(t("scale-infra-enroll", "Enroll a machine")) + '</h2>' +
        '<p>' + escapeHtml(t("scale-infra-enroll-help", "Add another machine from a role executable with a short-lived enrollment token. The machine registers outbound and reports heartbeat, version and capacity.")) + '</p></section>';
    } catch (error) {
      root.innerHTML = '<p role="alert">' + escapeHtml(t("scale-infra-error", "Could not load infrastructure status")) + ' (' + escapeHtml(error.message) + ')</p>';
    }
  }
  document.addEventListener("DOMContentLoaded", function () {
    const button = document.getElementById("infra-refresh");
    if (button) button.addEventListener("click", render);
    render();
  });
})();
