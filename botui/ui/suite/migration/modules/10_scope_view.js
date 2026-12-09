"use strict";

/* #3138 — the scope panel: one card per scope, each row a surface that exists.
 *
 * Counts are read from the inventory snapshot already in `M.state.inventory`
 * (items carry a `surface`); when no snapshot is loaded the card says so
 * instead of printing a zero. Targets and gaps come from 08_scope_registry.js,
 * the probe state from 09_scope_probe.js. Nothing is written from here.
 */

(function (namespace) {
  var M = namespace;
  var scopes = M.scopes || {};

  function countBySurface() {
    var inventory = M.state.inventory || {};
    if (!inventory.loadedAt) return null;
    var counts = {};
    (inventory.items || []).forEach(function (item) {
      var surface = item.surface || item.surface_key || "";
      counts[surface] = (counts[surface] || 0) + 1;
    });
    return counts;
  }

  function itemsOf(surface) {
    return (M.state.inventory.items || []).filter(function (item) {
      return (item.surface || item.surface_key || "") === surface;
    });
  }

  function leadText(row) {
    if (row.kind === "route") return row.method || "GET";
    if (row.kind === "table") return "SQL";
    if (row.kind === "job") return "JOB";
    return "—";
  }

  function pill(text, tone) {
    var node = M.el("span", "gb-mig-pill", text);
    if (tone) node.setAttribute("data-class", tone);
    return node;
  }

  /* A three-cell row: lead (verb, "SQL", "JOB" or a pill), the description with
   * its path and the evidence line, and a trailing cell for the state pill. */
  function rowShell(lead) {
    var node = M.el("div", "gb-mig-conflict");
    node.appendChild(lead);
    var body = M.el("div");
    node.appendChild(body);
    var tail = M.el("span");
    node.appendChild(tail);
    return { node: node, body: body, tail: tail };
  }

  function targetRow(row) {
    var shell = rowShell(M.el("span", "gb-mig-mono", leadText(row)));
    shell.body.appendChild(M.el("span", null, M.t(row.labelKey, row.label)));
    var where = row.kind === "route" ? row.path : row.name;
    if (where) shell.body.appendChild(M.el("span", "gb-mig-sub gb-mig-mono", where));
    if (row.evidence) shell.body.appendChild(M.el("span", "gb-mig-sub gb-mig-mono", row.evidence));
    return shell;
  }

  function gapRow(row, missingLabel) {
    var shell = rowShell(M.el("span", "gb-mig-mono", leadText(row)));
    shell.body.appendChild(M.el("span", null, M.t(row.labelKey, row.label)));
    if (row.evidence) shell.body.appendChild(M.el("span", "gb-mig-sub gb-mig-mono", row.evidence));
    shell.tail.appendChild(pill(missingLabel, "blocking"));
    return shell.node;
  }

  function noteRow(label, tone, text) {
    var shell = rowShell(pill(label, tone));
    shell.body.appendChild(M.el("span", null, text));
    return shell.node;
  }

  function previewRow(scope, counts) {
    var body;
    if (!counts) {
      body = M.t("migration-scope-preview-unknown",
        "Load an inventory snapshot to preview what this scope holds.");
    } else {
      var items = itemsOf(scope.id);
      if (!items.length) {
        body = M.t("migration-scope-preview-empty", "Nothing in the snapshot for this scope.");
      } else {
        var names = items.slice(0, 4).map(function (item) {
          return item.name || item.path || item.id || "";
        });
        body = names.join(", ");
        if (items.length > names.length) {
          body += " · " + M.t("migration-scope-preview-more", "+{count} more", {
            count: M.fmtInt(items.length - names.length)
          });
        }
      }
    }
    return noteRow(M.t("migration-scope-preview", "Preview"), "info", body);
  }

  function probePill(scope) {
    if (!scopes.probe) return null;
    var result = scopes.probe.resultFor(scope.id);
    var style = scopes.probe.pillState(result.state);
    var node = M.el("span", "gb-mig-pill", scopes.probe.stateText(result.state));
    node.setAttribute(style.attribute, style.value);
    if (result.status) {
      node.title = M.t("migration-scope-probe-status", "HTTP {status}", { status: result.status });
    }
    if (result.path) node.setAttribute("data-probe", result.path);
    return node;
  }

  function scopeCard(scope, counts) {
    var card = M.el("section", "gb-mig-card");
    card.setAttribute("data-scope", scope.id);

    var head = M.el("div", "gb-mig-card-head");
    head.appendChild(M.el("h2", null, M.surfaceLabel(scope.id)));
    if (!counts) {
      head.appendChild(pill(M.t("migration-scope-count-unknown", "Not measured (no inventory snapshot)"), "info"));
    } else {
      head.appendChild(pill(M.t("migration-scope-count", "{count} items in the snapshot", {
        count: M.fmtInt(counts[scope.id] || 0)
      }), "info"));
    }
    card.appendChild(head);

    (scope.targets || []).forEach(function (row) {
      var shell = targetRow(row);
      if (scope.probe && row.path === scope.probe.path) {
        var state = probePill(scope);
        if (state) shell.tail.appendChild(state);
      }
      card.appendChild(shell.node);
    });

    (scope.gaps || []).forEach(function (row) {
      card.appendChild(gapRow(row, M.t("migration-scope-no-path", "No route or table accepts this asset yet.")));
    });

    card.appendChild(previewRow(scope, counts));

    (scope.warnings || []).forEach(function (warning) {
      card.appendChild(noteRow(M.t("migration-scope-warning", "Warning"), "warning",
        M.t(warning.key, warning.text)));
    });

    if (scope.verify) {
      card.appendChild(noteRow(M.t("migration-scope-verify", "Verify"), "info",
        M.t(scope.verify.key, scope.verify.text)));
    }

    return card;
  }

  function renderSummary(counts) {
    var host = document.querySelector("[data-scope-summary]");
    if (!host) return;
    host.textContent = "";
    var withPath = 0;
    var gaps = 0;
    var probed = 0;
    var answering = 0;
    (scopes.LIST || []).forEach(function (scope) {
      withPath += (scope.targets || []).filter(function (row) {
        return row.kind !== "gap";
      }).length;
      gaps += (scope.gaps || []).length;
      if (scope.probe && scopes.probe) {
        var result = scopes.probe.resultFor(scope.id);
        if (result.state !== "unprobed") probed += 1;
        if (result.state === "ok") answering += 1;
      }
    });
    var cards = [
      { label: M.t("migration-scope-stat-paths", "Targets with a path"), value: M.fmtInt(withPath) },
      {
        label: M.t("migration-scope-stat-gaps", "Assets without a path"),
        value: M.fmtInt(gaps),
        tone: gaps ? "warn" : null
      },
      {
        label: M.t("migration-scope-stat-answering", "Targets answering"),
        value: probed ? M.fmtInt(answering) + " / " + M.fmtInt(probed) : "—"
      }
    ];
    cards.forEach(function (card) {
      var node = M.el("div", "gb-mig-stat");
      if (card.tone) node.setAttribute("data-tone", card.tone);
      node.appendChild(M.el("span", "gb-mig-stat-label", card.label));
      node.appendChild(M.el("span", "gb-mig-stat-value", card.value));
      host.appendChild(node);
    });
    if (counts) {
      host.appendChild(M.el("p", "gb-mig-note", M.t("migration-scope-counts-source",
        "Counts are read from the loaded inventory snapshot.")));
    }
  }

  function renderProbeState() {
    var host = document.querySelector("[data-scope-probe-state]");
    if (!host || !scopes.probe) return;
    var stamp = scopes.probe.lastRun();
    if (!stamp) {
      host.textContent = M.t("migration-scope-probe-unprobed", "Not probed yet");
      return;
    }
    var time = new Date(stamp);
    var text = isNaN(time.getTime())
      ? stamp
      : new Intl.DateTimeFormat(document.documentElement.lang || "en", {
        hour: "2-digit",
        minute: "2-digit",
        second: "2-digit"
      }).format(time);
    host.textContent = M.t("migration-scope-probe-at", "Probed at {time}", { time: text });
  }

  function render() {
    var host = document.querySelector("[data-scope-list]");
    if (!host) return;
    var counts = countBySurface();
    host.textContent = "";
    (scopes.LIST || []).forEach(function (scope) {
      host.appendChild(scopeCard(scope, counts));
    });
    renderSummary(counts);
    renderProbeState();
  }

  scopes.view = { render: render, renderProbeState: renderProbeState };
})(window.GBMigration = window.GBMigration || {});
