"use strict";
(function () {
  var A = window.GBApprovals;
  if (!A) return;
  var t = A.t;

  var state = {
    available: false,
    loading: false,
    stale: false,
    error: "",
    currentHash: "",
    approvedHash: "",
    boundHash: "",
    fetchedAt: "",
    diff: [],
    firstReview: false,
    content: "",
    boundContent: "",
    liveAvailable: false
  };

  function shortHash(hash) {
    return hash ? String(hash).substring(0, 12) : "";
  }

  function hex(buffer) {
    var bytes = new Uint8Array(buffer);
    var out = "";
    for (var i = 0; i < bytes.length; i += 1) {
      out += bytes[i].toString(16).padStart(2, "0");
    }
    return out;
  }

  function sha256(text) {
    if (!window.crypto || !window.crypto.subtle || !window.TextEncoder) {
      return Promise.resolve("");
    }
    return window.crypto.subtle.digest("SHA-256", new window.TextEncoder().encode(text))
      .then(hex).catch(function () { return ""; });
  }

  // A review point can still show the bound revision when the live document
  // read is denied or offline. Settle both reads independently instead of
  // failing the whole comparison on the weaker one.
  function settle(promise) {
    return promise.then(function (value) {
      return { ok: true, value: value };
    }, function (error) {
      return { ok: false, error: error };
    });
  }

  function seenKey(record) {
    return "gb:appr:seen:" + record.id;
  }

  function readSeen(record) {
    try {
      var raw = window.sessionStorage.getItem(seenKey(record));
      return raw ? JSON.parse(raw) : null;
    } catch (error) {
      console.warn("Approvals: revision snapshot unavailable", error);
      return null;
    }
  }

  function writeSeen(record, snapshot) {
    try {
      window.sessionStorage.setItem(seenKey(record), JSON.stringify(snapshot));
    } catch (error) {
      console.warn("Approvals: cannot keep the revision snapshot", error);
    }
  }

  // Line-level comparison: trim the common prefix/suffix, then show the
  // remaining old lines as removed and the new lines as added. That is enough
  // to highlight "what changed since my last review" without a diff library.
  function lineDiff(before, after) {
    var oldLines = String(before || "").split("\n");
    var newLines = String(after || "").split("\n");
    var start = 0;
    while (start < oldLines.length && start < newLines.length &&
      oldLines[start] === newLines[start]) start += 1;
    var oldEnd = oldLines.length - 1;
    var newEnd = newLines.length - 1;
    while (oldEnd >= start && newEnd >= start && oldLines[oldEnd] === newLines[newEnd]) {
      oldEnd -= 1;
      newEnd -= 1;
    }
    var out = [];
    for (var i = start; i <= oldEnd && out.length < 40; i += 1) {
      out.push({ kind: "removed", text: oldLines[i] });
    }
    for (var j = start; j <= newEnd && out.length < 80; j += 1) {
      out.push({ kind: "added", text: newLines[j] });
    }
    return out;
  }

  function setState(next) {
    Object.keys(next).forEach(function (key) { state[key] = next[key]; });
    render();
    A.state.revisionStale = state.stale;
    if (A.state.record) {
      var draft = {
        actor: draftValue("apprActor"), reason: draftValue("apprReason"),
        comment: draftValue("apprComment"), hash: draftValue("apprHash")
      };
      A.render.renderDetail(A.state.record);
      A.render.renderActions(A.state.record);
      restoreDraft(draft);
    }
  }

  function draftValue(id) {
    var el = document.getElementById(id);
    return el ? el.value : "";
  }

  function restoreDraft(draft) {
    if (!draft) return;
    var fields = { apprActor: draft.actor, apprReason: draft.reason,
      apprComment: draft.comment, apprHash: draft.hash };
    Object.keys(fields).forEach(function (id) {
      var el = document.getElementById(id);
      if (el) el.value = fields[id];
    });
  }

  function load(record) {
    if (!record || !record.id) {
      setState({ available: false, loading: false, stale: false, error: "", diff: [] });
      return Promise.resolve(null);
    }
    var doc = record.doc_id;
    if (!doc) {
      setState({
        available: false, loading: false, stale: false, diff: [],
        error: t("approvals-revision-no-document", "This request has no document reference to compare.")
      });
      return Promise.resolve(null);
    }
    setState({ loading: true, available: false, stale: false, diff: [], error: "",
      currentHash: "", approvedHash: record.version_hash || "", content: "" });
    return A.api.getDocument(doc).then(function (document) {
      var content = document && typeof document.content === "string" ? document.content : "";
      var serverHash = document && (document.version_hash || document.revision_hash) || "";
      return sha256(content).then(function (digest) {
        var currentHash = serverHash || digest;
        var seen = readSeen(record);
        var stale = Boolean(currentHash && record.version_hash &&
          currentHash !== record.version_hash);
        var diff = seen && typeof seen.content === "string"
          ? lineDiff(seen.content, content) : [];
        if (!seen) {
          writeSeen(record, { hash: currentHash, content: content, at: new Date().toISOString() });
        }
        setState({
          available: true,
          loading: false,
          stale: stale,
          error: "",
          currentHash: currentHash,
          approvedHash: record.version_hash || "",
          fetchedAt: new Date().toISOString(),
          diff: diff,
          firstReview: !seen,
          content: content
        });
        return { stale: stale, hash: currentHash };
      });
    }).catch(function (error) {
      var denied = error && (error.status === 401 || error.status === 403);
      setState({
        available: false,
        loading: false,
        stale: false,
        diff: [],
        error: denied
          ? t("approvals-revision-denied", "Not authorized to read this document revision.")
          : t("approvals-revision-unavailable",
            "The document revision could not be read. Approval stays available, but compare it first.")
      });
      return null;
    });
  }

  function markReviewed(record) {
    if (!record || !state.available) return;
    var content = state.content || "";
    writeSeen(record, { hash: state.currentHash, content: content, at: new Date().toISOString() });
    state.firstReview = false;
    state.diff = [];
    render();
  }

  // The button stores the revision the reviewer has just seen, so the next
  // external change is highlighted on the next comparison.
  function refresh() {
    return load(A.state.record);
  }

  function chip(kind, text) {
    var span = document.createElement("span");
    span.className = "gb-appr-rev-chip " + kind;
    span.textContent = text;
    return span;
  }

  function render() {
    var host = document.getElementById("apprRevision");
    if (!host) return;
    host.textContent = "";
    if (state.loading) {
      host.appendChild(document.createTextNode(t("approvals-revision-loading",
        "Comparing the document revision…")));
      return;
    }
    if (!state.available) {
      var note = document.createElement("p");
      note.className = "gb-appr-empty";
      note.textContent = state.error || t("approvals-revision-no-selection",
        "Select an approval to compare its document revision.");
      host.appendChild(note);
      return;
    }
    var head = document.createElement("div");
    head.className = "gb-appr-rev-head";
    head.appendChild(chip(state.stale ? "mismatch" : "match", state.stale
      ? t("approvals-revision-mismatch", "Revision changed")
      : t("approvals-revision-match", "Revision matches")));
    head.appendChild(chip("hash", t("approvals-label-version") + ": " +
      (shortHash(state.approvedHash) || "—")));
    head.appendChild(chip("hash", t("approvals-revision-current", "Current") + ": " +
      (shortHash(state.currentHash) || "—")));
    host.appendChild(head);

    if (state.stale) {
      var warning = document.createElement("p");
      warning.className = "gb-appr-rev-warning";
      warning.setAttribute("role", "alert");
      warning.textContent = t("approvals-revision-blocked",
        "The document changed after this route was created. Approve, request changes and sign stay blocked; request a fresh comparison.");
      host.appendChild(warning);
    }

    if (state.firstReview) {
      var first = document.createElement("p");
      first.className = "gb-appr-empty";
      first.textContent = t("approvals-revision-first",
        "First comparison for this session. The next external change is shown here.");
      host.appendChild(first);
    } else if (state.diff.length) {
      var label = document.createElement("p");
      label.className = "gb-appr-rev-diff-label";
      label.textContent = t("approvals-revision-diff", "Changes since your last comparison");
      host.appendChild(label);
      var list = document.createElement("ul");
      list.className = "gb-appr-rev-diff";
      state.diff.forEach(function (line) {
        var item = document.createElement("li");
        item.className = line.kind;
        item.textContent = (line.kind === "added" ? "+ " : "− ") + line.text;
        list.appendChild(item);
      });
      host.appendChild(list);
    }

    var actions = document.createElement("div");
    actions.className = "gb-appr-rev-actions";
    var button = document.createElement("button");
    button.type = "button";
    button.className = "gb-appr-btn";
    button.textContent = t("approvals-revision-refresh", "Refresh comparison");
    button.addEventListener("click", function () {
      button.disabled = true;
      load(A.state.record).finally(function () { button.disabled = false; });
    });
    actions.appendChild(button);
    if (!state.firstReview && (state.diff.length || state.stale)) {
      var accept = document.createElement("button");
      accept.type = "button";
      accept.className = "gb-appr-btn";
      accept.textContent = t("approvals-revision-reviewed", "Update comparison baseline");
      accept.addEventListener("click", function () {
        markReviewed(A.state.record);
        A.setStatus(t("approvals-revision-marked",
          "Comparison baseline updated to the current revision. The approval stays blocked until it is re-routed."));
      });
      actions.appendChild(accept);
    }
    if (state.fetchedAt) {
      var stamp = document.createElement("span");
      stamp.className = "gb-appr-mono";
      stamp.textContent = A.format("approvals-revision-fetched", {
        time: state.fetchedAt.replace("T", " ").slice(0, 19)
      });
      actions.appendChild(stamp);
    }
    host.appendChild(actions);
  }

  A.revision = {
    state: state,
    load: load,
    refresh: refresh,
    markReviewed: markReviewed,
    render: render,
    blocked: function () {
      return Boolean(state.available && state.stale);
    }
  };
})();
