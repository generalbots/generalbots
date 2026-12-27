"use strict";
(function () {
  function escText(v) {
    if (window.GBShared && window.GBShared.html && typeof window.GBShared.html.escape === "function") {
      return window.GBShared.html.escape(v);
    }
    return String(v == null ? "" : v)
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;")
      .replace(/'/g, "&#39;");
  }

  function paperMarkdown(text) {
    var html = "";
    var list = null;
    var codeLines = null;
    function closeList() { if (list) { html += "</" + list + ">"; list = null; } }
    function bold(value) {
      var escaped = escText(value);
      return escaped.replace(/\*\*(.+?)\*\*/g, "<strong>$1</strong>").replace(/\*(.+?)\*/g, "<em>$1</em>");
    }
    String(text).split(/\r?\n/).forEach(function (line) {
      var trimmed = line.trim();
      if (/^```/.test(trimmed)) {
        if (codeLines !== null) {
          closeList();
          html += "<pre><code>" + codeLines.map(escText).join("\n") + "</code></pre>";
          codeLines = null;
        } else {
          closeList();
          codeLines = [];
        }
        return;
      }
      if (codeLines !== null) {
        codeLines.push(line);
        return;
      }
      if (!trimmed) { closeList(); return; }
      if (/^#{1,3}\s+/.test(trimmed)) {
        closeList();
        html += "<h2>" + bold(trimmed.replace(/^#{1,3}\s+/, "")) + "</h2>";
      } else if (/^>\s?/.test(trimmed)) {
        closeList();
        html += "<blockquote><p>" + bold(trimmed.replace(/^>\s?/, "")) + "</p></blockquote>";
      } else if (/^---+$/.test(trimmed)) {
        closeList();
        html += "<hr>";
      } else if (/^- \[[ xX]\]\s+/.test(trimmed)) {
        if (list !== "ul") { closeList(); html += "<ul class=\"todo-list\">"; list = "ul"; }
        var checked = /^- \[[xX]\]/.test(trimmed) ? " checked" : "";
        html += "<li><input type=\"checkbox\"" + checked + "> " + bold(trimmed.replace(/^- \[[ xX]\]\s+/, "")) + "</li>";
      } else if (/^[-*]\s+/.test(trimmed)) {
        if (list !== "ul") { closeList(); html += "<ul>"; list = "ul"; }
        html += "<li>" + bold(trimmed.replace(/^[-*]\s+/, "")) + "</li>";
      } else if (/^\d+[.)]\s+/.test(trimmed)) {
        if (list !== "ol") { closeList(); html += "<ol>"; list = "ol"; }
        html += "<li>" + bold(trimmed.replace(/^\d+[.)]\s+/, "")) + "</li>";
      } else {
        closeList();
        html += "<p>" + bold(trimmed) + "</p>";
      }
    });
    if (codeLines !== null) {
      html += "<pre><code>" + codeLines.map(escText).join("\n") + "</code></pre>";
    }
    closeList();
    return html;
  }

  function t(key, fallback) {
    return window.gbT ? window.gbT(key, fallback) : fallback;
  }

  function saveStatus(state, label, retry) {
    var el = document.getElementById("save-status");
    if (!el) return;
    el.setAttribute("data-state", state);
    el.textContent = label;
    el.title = retry ? t("paper-save-retry-hint", "Click to retry saving") : label;
    el.style.cursor = retry ? "pointer" : "";
    el.onclick = retry || null;
  }

  function persist(appRoot, root) {
    var titleEl = document.getElementById("paper-title");
    var title = titleEl && titleEl.innerText.trim();
    if (!title) {
      var heading = root.querySelector("h1, h2, h3");
      title = heading && heading.textContent.trim();
    }
    if (!titleEl.innerText.trim() && title) titleEl.textContent = title;
    var noteId = appRoot.getAttribute("data-note-id");
    if (!noteId && root && root.getAttribute) {
      noteId = root.getAttribute("data-note-id") || "";
    }
    if (!noteId && root && root.closest) {
      var owner = root.closest("[data-note-id]");
      noteId = owner ? owner.getAttribute("data-note-id") || "" : "";
    }
    if (noteId) {
      appRoot.setAttribute("data-note-id", noteId);
    } else {
      noteId = "note-" + Date.now().toString(36) + "-" +
        Math.random().toString(36).slice(2, 8);
      appRoot.setAttribute("data-note-id", noteId);
    }
    saveStatus("syncing", t("paper-saving", "Saving…"));
    return fetch("/api/ui/paper/autosave", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        id: noteId,
        title: title || "Untitled",
        content: root.innerHTML,
      }),
    }).then(function (resp) {
      if (!resp.ok) throw new Error("autosave failed (" + resp.status + ")");
      saveStatus("saved", t("paper-saved", "Saved"));
      if (window.htmx && document.getElementById("paper-list")) {
        window.htmx.ajax("GET", "/api/ui/paper/list", { target: "#paper-list" });
      }
    }).catch(function (error) {
      if (window.console && console.warn) console.warn("[paper] autosave failed:", error);
      saveStatus("error", t("paper-save-failed", "Not saved — retry"),
        function () { persist(appRoot, root); });
    });
  }

  function apply(payload) {
    var root = document.getElementById("editor-content") ||
      document.querySelector(".editor-content") ||
      document.querySelector("#paper-editor, .paper-editor");
    if (!root) return;
    (payload.ops || []).forEach(function (op) {
      if (op.op === "append_block" || op.op === "update_block") {
        var el = document.createElement(op.type === "heading" ? "h2" : "p");
        if (op.id) el.setAttribute("data-delta-id", op.id);
        el.textContent = (typeof op.text === "string") ? op.text : (Array.isArray(op.runs) ? op.runs.map(function(r){return typeof r==="string"?r:(r.text||"");}).join("") : "");
        var ex = op.id && root.querySelector('[data-delta-id="'+op.id+'"]');
        if (ex) ex.replaceWith(el); else root.appendChild(el);
      }
      if (op.op === "delete_block" && op.id) { var d=root.querySelector('[data-delta-id="'+op.id+'"]'); if(d)d.remove(); }
      if (op.op === "clear") root.innerHTML = "";
      if (op.op === "fill") {
        var field = String(op.field || "").toLowerCase();
        var target = field.indexOf("title") >= 0
          ? (document.getElementById("paper-title") || document.querySelector("#paper-title, .paper-title"))
          : root;
        if (target) {
          if (target === root) {
            target.innerHTML = paperMarkdown(op.value || "");
          } else {
            target.textContent = String(op.value || "");
          }
        }
      }
    });
    var appRoot = document.getElementById("paper-app");
    if (appRoot && root.innerHTML.trim()) persist(appRoot, root);
  }

  window.__gbPaperMarkdown = paperMarkdown;

  function tryRegisterPaper() {
    if (window.GBDocDelta) window.GBDocDelta.register("paper", apply);
  }
  if (window.GBDocDelta) {
    tryRegisterPaper();
  } else if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", tryRegisterPaper, { once: true });
  } else {
    tryRegisterPaper();
  }
})();
