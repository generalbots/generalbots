"use strict";
(function (window) {
  var NS = window.DocsReview;
  if (!NS) return;

  function el(tag, cls) {
    var node = document.createElement(tag);
    if (cls) node.className = cls;
    return node;
  }

  function i18n(node, key, fallback) {
    node.setAttribute("data-i18n", key);
    node.textContent = NS.tr(key, fallback);
    return node;
  }

  function authHeaders() {
    var token = "";
    if (typeof window.getGBAccessToken === "function") token = window.getGBAccessToken() || "";
    if (!token && window.localStorage) token = window.localStorage.getItem("gb-access-token") || "";
    if (!token && window.sessionStorage) token = window.sessionStorage.getItem("gb-access-token") || "";
    var headers = { "Content-Type": "application/json" };
    if (token) headers.Authorization = "Bearer " + token;
    return headers;
  }

  function fetchJson(url, options) {
    var request = window.fetch;
    if (typeof request !== "function") return Promise.reject(new Error("fetch unavailable"));
    return request.call(window, url, options || {}).then(function (response) {
      if (!response.ok) throw new Error("HTTP " + response.status);
      return response.json();
    });
  }

  function docIdOf(item) {
    return String((item && (item.id || item.doc_id || item.document_id)) || "");
  }

  function docTitleOf(item) {
    return String((item && (item.title || item.name || item.doc_title || item.path)) || docIdOf(item));
  }

  function docMetaOf(item) {
    if (!item) return "";
    var bits = [];
    var folder = item.folder || item.folder_name || "";
    if (!folder && item.path) folder = String(item.path).replace(/[\\/][^\\/]*$/, "");
    if (folder) bits.push(folder);
    var stamp = item.updated_at || item.modified_at || item.modified || item.updated || "";
    if (stamp) {
      var date = new Date(stamp);
      if (!isNaN(date.getTime())) {
        try { stamp = date.toLocaleDateString(); } catch (error) { stamp = String(stamp); }
      }
      bits.push(String(stamp));
    }
    return bits.join(" · ");
  }

  function normalizeDocs(data) {
    var list = Array.isArray(data) ? data
      : (data && (data.items || data.files || data.documents)) || [];
    var seen = {};
    return list.map(function (item) {
      return { id: docIdOf(item), title: docTitleOf(item), meta: docMetaOf(item) };
    }).filter(function (entry) {
      if (!entry.id || seen[entry.id]) return false;
      seen[entry.id] = true;
      return true;
    });
  }

  function currentDocument() {
    var article = NS.getArticle ? NS.getArticle() : null;
    var id = "";
    if (typeof NS.serverDocId === "function") {
      id = NS.serverDocId();
    } else if (article && article.dataset) {
      id = article.dataset.docId || "";
    }
    if (!id && document.querySelector) {
      var view = document.querySelector("#doc-view[data-id]");
      if (view && view.getAttribute) id = view.getAttribute("data-id") || "";
    }
    if (id === "current") id = "";
    var title = "";
    var titleInput = document.getElementById ? document.getElementById("docTitle") : null;
    if (titleInput && titleInput.value) title = titleInput.value;
    return { id: id, title: title || NS.tr("docs-untitled", "Untitled Document") };
  }

  function hunkRow(hunk, refresh) {
    var row = el("div", "gb-review-hunk gb-review-hunk-" + hunk.type +
      (hunk.status === "open" ? "" : " gb-review-hunk-" + hunk.status));
    row.setAttribute("data-review-hunk", hunk.id);
    var head = el("div", "gb-review-hunk-head");
    var author = el("strong");
    author.textContent = hunk.author;
    head.appendChild(author);
    var kind = el("span", "gb-review-kind");
    kind.textContent = NS.typeLabel(hunk.type);
    head.appendChild(kind);
    var status = el("span", "gb-review-hunk-status");
    status.setAttribute("data-i18n", hunk.status === "open"
      ? "docs-review-open-changes" : ("docs-review-" + hunk.status));
    status.textContent = NS.tr(hunk.status === "open"
      ? "docs-review-open-changes" : ("docs-review-" + hunk.status),
      hunk.status === "open" ? "Open" : (hunk.status === "accepted" ? "Accepted" : "Rejected"));
    head.appendChild(status);
    row.appendChild(head);
    var text = el("pre", "gb-review-hunk-text");
    text.textContent = hunk.text;
    row.appendChild(text);
    if (hunk.status === "open") {
      var actions = el("div", "gb-review-hunk-actions");
      var accept = el("button", "gb-review-btn");
      i18n(accept, "docs-review-accept", "Accept");
      accept.setAttribute("type", "button");
      accept.addEventListener("click", function () {
        NS.acceptHunk(hunk.id);
        NS.statusKey("docs-review-status-hunk-accepted", "Hunk accepted");
        refresh();
      });
      actions.appendChild(accept);
      var reject = el("button", "gb-review-btn");
      i18n(reject, "docs-review-reject", "Reject");
      reject.setAttribute("type", "button");
      reject.addEventListener("click", function () {
        NS.rejectHunk(hunk.id);
        NS.statusKey("docs-review-status-hunk-rejected", "Hunk rejected");
        refresh();
      });
      actions.appendChild(reject);
      row.appendChild(actions);
    }
    return row;
  }

  function renderCompare(host) {
    var panel = host || document.getElementById("docs-review-compare");
    if (!panel) return;
    panel.textContent = "";
    panel.className = "gb-review-compare";
    var fields = el("div", "gb-review-compare-inputs");
    var left = document.createElement("textarea");
    left.className = "gb-review-textarea";
    left.id = "docs-review-left";
    left.setAttribute("data-i18n-placeholder", "docs-review-compare-left-placeholder");
    left.placeholder = NS.tr("docs-review-compare-left-placeholder", "Paste the original text");
    var right = document.createElement("textarea");
    right.className = "gb-review-textarea";
    right.id = "docs-review-right";
    right.setAttribute("data-i18n-placeholder", "docs-review-compare-right-placeholder");
    right.placeholder = NS.tr("docs-review-compare-right-placeholder", "Paste the edited text");
    var leftLabel = i18n(el("label"), "docs-review-compare-left", "Original text");
    leftLabel.appendChild(left);
    var rightLabel = i18n(el("label"), "docs-review-compare-right", "Edited text");
    rightLabel.appendChild(right);
    fields.appendChild(leftLabel);
    fields.appendChild(rightLabel);
    panel.appendChild(fields);
    var run = el("button", "gb-review-btn gb-review-btn-primary");
    run.setAttribute("type", "button");
    i18n(run, "docs-review-compare-run", "Show redline");
    panel.appendChild(run);
    var results = el("div", "gb-review-compare-results");
    panel.appendChild(results);

    function refresh() {
      results.textContent = "";
      var list = el("div", "gb-review-hunk-list");
      var hunks = NS.hunks();
      if (!hunks.length) {
        var none = el("p", "gb-review-empty");
        i18n(none, "docs-review-compare-no-diff", "No differences found");
        results.appendChild(none);
      } else {
        var heading = el("h4");
        i18n(heading, "docs-review-compare-hunks", "Redline hunks");
        results.appendChild(heading);
        hunks.forEach(function (hunk) { list.appendChild(hunkRow(hunk, refresh)); });
        results.appendChild(list);
      }
      var merge = el("div", "gb-review-merge");
      var mergeTitle = el("h4");
      i18n(mergeTitle, "docs-review-merge-preview", "Merge result preview");
      merge.appendChild(mergeTitle);
      var pre = el("pre", "gb-review-merge-text");
      pre.textContent = NS.mergeResult();
      merge.appendChild(pre);
      results.appendChild(merge);
    }

    run.addEventListener("click", function () {
      NS.computeRedline(left.value, right.value);
      refresh();
    });
    refresh();
  }
  NS.renderCompare = renderCompare;

  function renderComparison(results, data) {
    results.textContent = "";
    var comparison = (data && data.comparison) || {};
    var summary = comparison.summary || {};
    var differences = comparison.differences || [];
    var total = Number(summary.total_changes || differences.length || 0);
    var counts = el("p", "gb-review-compare-summary");
    counts.textContent = NS.tr("docs-review-compare-summary", "{ $count } change(s)", { count: total });
    results.appendChild(counts);
    if (!differences.length) {
      var none = el("p", "gb-review-empty");
      i18n(none, "docs-compare-no-differences", "No differences found.");
      results.appendChild(none);
      return;
    }
    var heading = el("h4");
    i18n(heading, "docs-review-compare-hunks", "Redline hunks");
    results.appendChild(heading);
    var list = el("div", "gb-review-compare-diffs");
    differences.slice(0, 200).forEach(function (diff) {
      var row = el("div", "gb-review-compare-diff");
      var before = String(diff.original_text || "");
      var after = String(diff.modified_text || "");
      var kind = el("span", "gb-review-compare-diff-kind");
      kind.textContent = String(diff.diff_type || "") + " @ " + String(diff.position || 0);
      row.appendChild(kind);
      if (before) {
        var removed = el("span", "gb-review-compare-diff-before");
        removed.textContent = before;
        row.appendChild(removed);
      }
      if (after) {
        var added = el("span", "gb-review-compare-diff-after");
        added.textContent = after;
        row.appendChild(added);
      }
      list.appendChild(row);
    });
    results.appendChild(list);
  }

  function renderComparePicker(host, shell) {
    var panel = host || document.getElementById("docs-review-compare");
    if (!panel) return;
    panel.textContent = "";
    panel.className = "gb-review-compare gb-review-compare-picker";
    var original = currentDocument();

    var origin = el("div", "gb-review-compare-origin");
    var originLabel = i18n(el("span", "gb-review-compare-label"),
      "docs-review-compare-left", "Original text");
    var originTitle = el("strong", "gb-review-compare-title");
    originTitle.textContent = original.title;
    origin.appendChild(originLabel);
    origin.appendChild(originTitle);
    panel.appendChild(origin);

    var chosen = el("div", "gb-review-compare-chosen");
    chosen.setAttribute("role", "status");
    chosen.setAttribute("aria-live", "polite");
    chosen.dataset.kind = "info";
    chosen.textContent = NS.tr("docs-review-compare-pick", "Choose a second file");
    panel.appendChild(chosen);

    var list = el("div", "gb-review-compare-list");
    list.setAttribute("role", "listbox");
    panel.appendChild(list);

    var hidden = document.createElement("input");
    hidden.setAttribute("type", "hidden");
    hidden.setAttribute("name", "modified_doc_id");
    hidden.value = "";
    panel.appendChild(hidden);

    var actions = el("div", "gb-review-compare-actions");
    var texts = el("button", "gb-review-btn");
    texts.setAttribute("type", "button");
    i18n(texts, "docs-review-compare-texts", "Compare texts");
    var cancel = el("button", "gb-review-btn");
    cancel.setAttribute("type", "button");
    i18n(cancel, "docs-review-compare-cancel", "Cancel");
    var compare = el("button", "gb-review-btn gb-review-btn-primary");
    compare.setAttribute("type", "button");
    compare.disabled = true;
    i18n(compare, "docs-review-compare-versions", "Compare versions");
    actions.appendChild(texts);
    actions.appendChild(cancel);
    actions.appendChild(compare);
    panel.appendChild(actions);

    var results = el("div", "gb-review-compare-results");
    panel.appendChild(results);

    var selected = null;

    function hint(message, kind) {
      chosen.textContent = message;
      chosen.dataset.kind = kind || "info";
    }

    function select(entry) {
      if (!entry || !entry.id) {
        hint(NS.tr("docs-review-compare-pick", "Choose a second file"), "warning");
        return;
      }
      if (original.id && entry.id === original.id) {
        hint(NS.tr("docs-review-compare-same", "Choose another version."), "warning");
        return;
      }
      selected = entry;
      hidden.value = entry.id;
      hint(entry.title, "success");
      var rows = list.querySelectorAll ? list.querySelectorAll("[data-doc-id]") : [];
      Array.prototype.forEach.call(rows, function (row) {
        var on = row.getAttribute("data-doc-id") === entry.id;
        row.setAttribute("aria-selected", on ? "true" : "false");
        if (row.classList) row.classList.toggle("gb-review-compare-file-active", on);
      });
      compare.disabled = !(original.id && entry.id !== original.id);
    }

    function renderList(entries) {
      list.textContent = "";
      entries.forEach(function (entry) {
        if (original.id && entry.id === original.id) {
          original.title = entry.title;
          originTitle.textContent = entry.title;
        }
      });
      var candidates = entries.filter(function (entry) {
        return !original.id || entry.id !== original.id;
      });
      if (!candidates.length) {
        var empty = el("p", "gb-review-empty");
        empty.textContent = NS.tr("docs-review-compare-no-doc", "No other documents found.");
        list.appendChild(empty);
        return;
      }
      candidates.forEach(function (entry) {
        var row = el("button", "gb-review-compare-file");
        row.setAttribute("type", "button");
        row.setAttribute("role", "option");
        row.setAttribute("aria-selected", "false");
        row.setAttribute("data-doc-id", entry.id);
        row.style.cssText = "display:grid;grid-template-columns:minmax(0,1fr) auto;" +
          "gap:.25rem .75rem;min-block-size:48px;text-align:start;width:100%;";
        var name = el("strong");
        name.textContent = entry.title;
        row.appendChild(name);
        if (entry.meta) {
          var meta = el("span", "gb-review-compare-file-meta");
          meta.textContent = entry.meta;
          row.appendChild(meta);
        }
        row.addEventListener("click", function () { select(entry); });
        list.appendChild(row);
      });
    }

    function loadDocuments() {
      list.textContent = NS.tr("docs-review-compare-loading", "Loading documents…");
      fetchJson("/api/docs/list")
        .then(function (data) { renderList(normalizeDocs(data)); })
        .catch(function () {
          list.textContent = "";
          var error = el("p", "gb-review-empty");
          error.textContent = NS.tr("docs-review-compare-list-failed",
            "Documents could not be loaded. Try again.");
          list.appendChild(error);
        });
    }

    compare.addEventListener("click", function () {
      if (!original.id) {
        hint(NS.tr("docs-review-compare-needs-saved",
          "Open a saved document before comparing."), "warning");
        return;
      }
      if (!selected || !selected.id) {
        hint(NS.tr("docs-review-compare-pick", "Choose a second file"), "warning");
        return;
      }
      if (selected.id === original.id) {
        hint(NS.tr("docs-review-compare-same", "Choose another version."), "warning");
        return;
      }
      compare.disabled = true;
      results.textContent = NS.tr("docs-compare-running", "Comparing…");
      fetchJson("/api/docs/compare", {
        method: "POST",
        headers: authHeaders(),
        body: JSON.stringify({ original_doc_id: original.id, modified_doc_id: selected.id })
      })
        .then(function (data) { renderComparison(results, data); })
        .catch(function () {
          results.textContent = NS.tr("docs-compare-failed", "Compare failed. Try again.");
        })
        .then(function () { compare.disabled = false; });
    });

    cancel.addEventListener("click", function () {
      if (shell && typeof shell.close === "function") shell.close();
    });
    texts.addEventListener("click", function () {
      if (shell && typeof shell.close === "function") shell.close();
      openTextCompare();
    });

    loadDocuments();
  }
  NS.renderComparePicker = renderComparePicker;

  function openTextCompare() {
    if (!NS.dialog || !NS.dialog.shell) return;
    var shell = NS.dialog.shell({
      titleKey: "docs-review-compare-title",
      titleFallback: "Compare two documents"
    });
    renderCompare(shell.body);
    return shell.close;
  }
  NS.openTextCompare = openTextCompare;

  function openCompare() {
    if (!NS.dialog || !NS.dialog.shell) return;
    var shell = NS.dialog.shell({
      titleKey: "docs-review-compare-title",
      titleFallback: "Compare two documents"
    });
    renderComparePicker(shell.body, shell);
    return shell.close;
  }
  NS.openCompare = openCompare;
})(window);
