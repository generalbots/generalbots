"use strict";

/*
 * Lists — member CSV export.
 *
 * The card/detail Export action downloads the list's actual members
 * (`GET /api/xrm/lists/:id/members`), not just the list header row. CSV cells
 * are quoted and formula-prefixed when they start with an executable marker.
 */
(function (window) {
  if (window.GBListsExport) return;

  function t(key, fallback, params) {
    var text = typeof window.gbT === "function" ? window.gbT(key, fallback) : fallback;
    if (!params) return text;
    return Object.keys(params).reduce(function (out, name) {
      return out.split("{" + name + "}").join(String(params[name]));
    }, text);
  }

  function toast(message, kind) {
    if (message && window.GBToasts && typeof window.GBToasts.show === "function") {
      window.GBToasts.show("Lists", message, kind || "success");
    }
  }

  function csvCell(value) {
    var text = String(value == null ? "" : value);
    if (/^[=+\-@\t\r]/.test(text)) text = "'" + text;
    return '"' + text.replace(/"/g, '""') + '"';
  }

  function membersCsv(members) {
    var lines = ["Name,Email,Subscribed"];
    (members || []).forEach(function (member) {
      var subscribed = member && member.subscribed === false ? "false" : "true";
      lines.push([
        csvCell(member && member.name != null ? member.name : ""),
        csvCell(member && member.email != null ? member.email : ""),
        csvCell(subscribed)
      ].join(","));
    });
    return lines.join("\n") + "\n";
  }

  function downloadFile(content, filename, mime) {
    var blob = new Blob([content], { type: mime });
    var url = URL.createObjectURL(blob);
    var link = document.createElement("a");
    link.href = url;
    link.download = filename;
    document.body.appendChild(link);
    link.click();
    if (link.parentNode) link.parentNode.removeChild(link);
    setTimeout(function () { URL.revokeObjectURL(url); }, 1000);
  }

  function errorText(response) {
    return response.text().then(function (raw) {
      var text = String(raw || "").trim();
      if (text) {
        try {
          var body = JSON.parse(text);
          text = body.message || body.error || body.code || text;
        } catch (error) { void error; }
      }
      return text && text.charAt(0) !== "<" && text.length <= 300
        ? text : t("lists-export-failed", "Could not export this list.");
    }).catch(function () {
      return t("lists-export-failed", "Could not export this list.");
    });
  }

  async function exportList(listId) {
    var list = (window.allLists || []).filter(function (item) {
      return String(item.id) === String(listId);
    })[0];
    if (!list) return;
    try {
      var response = await fetch("/api/xrm/lists/" + encodeURIComponent(listId) + "/members", {
        credentials: "same-origin",
        headers: { "Accept": "application/json" }
      });
      if (!response.ok) {
        var message = await errorText(response);
        toast(message, "error");
        return;
      }
      var data = await response.json();
      var members = data && Array.isArray(data.members) ? data.members : [];
      var filename = String(list.name || "list").replace(/[^a-zA-Z0-9._-]+/g, "_") + ".csv";
      downloadFile(membersCsv(members), filename, "text/csv;charset=utf-8");
      toast(t("lists-export-success", "Export started."), "success");
    } catch (error) {
      console.error("exportList:", error);
      toast(t("lists-export-failed", "Could not export this list."), "error");
    }
  }

  window.GBListsExport = {
    exportList: exportList,
    membersCsv: membersCsv,
    csvCell: csvCell
  };
})(window);
