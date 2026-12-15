"use strict";
/* #3975 — Edit content opens a dedicated editor bound to the selected record
   and revision. The New approval draft is never read here, and a save is the
   only path that calls update-content. */
(function () {
  var A = window.GBApprovals;
  if (!A) return;
  var t = A.t;

  var editor = null;
  var token = 0;

  function dialog() { return document.getElementById("apprEditDialog"); }
  function contentBox() { return document.getElementById("apprEditContent"); }
  function saveButton() { return document.getElementById("apprEditSave"); }
  function cancelButton() { return document.getElementById("apprEditCancel"); }

  function shortHash(hash) { return hash ? String(hash).substring(0, 12) : "—"; }

  function format(key, fallback, params) {
    var text = t(key, fallback);
    Object.keys(params || {}).forEach(function (name) {
      text = text.split("{" + name + "}").join(String(params[name]));
    });
    return text;
  }

  function note(message, isError) {
    var el = document.getElementById("apprEditStatus");
    if (!el) return;
    el.textContent = message || "";
    el.className = "gb-appr-status" + (isError ? " gb-appr-error" : "");
  }

  function hint(message) {
    var el = document.getElementById("apprEditSource");
    if (el) el.textContent = message || "";
  }

  function setBusy(busy) {
    var save = saveButton();
    var cancel = cancelButton();
    var box = contentBox();
    var available = Boolean(editor && editor.available);
    if (save) {
      save.disabled = busy || !available;
      save.setAttribute("aria-busy", busy ? "true" : "false");
    }
    if (cancel) cancel.disabled = busy;
    if (box) box.disabled = busy || !available;
  }

  function show(d) {
    d.hidden = false;
    if (typeof d.showModal === "function") {
      if (!d.open) d.showModal();
    } else {
      d.setAttribute("open", "open");
    }
  }

  function close() {
    var current = editor;
    editor = null;
    var d = dialog();
    if (d) {
      if (typeof d.close === "function" && d.open) d.close();
      d.hidden = true;
      d.removeAttribute("open");
    }
    var box = contentBox();
    if (box) { box.value = ""; box.disabled = true; }
    var save = saveButton();
    if (save) { save.disabled = true; save.removeAttribute("aria-busy"); }
    var cancel = cancelButton();
    if (cancel) cancel.disabled = false;
    hint("");
    note("", false);
    var opener = current && current.opener;
    if (opener && typeof opener.focus === "function" && opener.isConnected !== false && !opener.disabled) {
      opener.focus({ preventScroll: true });
    }
  }

  function obsolete(loadToken) {
    return !editor || editor.token !== loadToken;
  }

  function settle(promise) {
    return promise.then(function (value) {
      return { ok: true, value: value };
    }, function (error) {
      return { ok: false, error: error };
    });
  }

  function apply(content, sourceHint, loadToken) {
    if (obsolete(loadToken)) return;
    if (A.state.selectedId !== editor.id) { close(); return; }
    editor.original = content;
    editor.available = true;
    editor.busy = false;
    var box = contentBox();
    if (box) {
      box.value = content;
      box.disabled = false;
    }
    hint(sourceHint || "");
    note("", false);
    setBusy(false);
    if (box && typeof box.focus === "function") box.focus();
  }

  function unavailable(loadToken) {
    if (obsolete(loadToken)) return;
    if (A.state.selectedId !== editor.id) { close(); return; }
    editor.available = false;
    editor.busy = false;
    var box = contentBox();
    if (box) { box.value = ""; box.disabled = true; }
    hint("");
    note(t("approvals-edit-unavailable",
      "Editing is unavailable: no editable document content could be loaded for this request."), true);
    setBusy(false);
    var cancel = cancelButton();
    if (cancel && typeof cancel.focus === "function") cancel.focus();
  }

  function load(record, loadToken) {
    var liveCall = record.doc_id
      ? settle(A.api.getDocument(record.doc_id))
      : Promise.resolve({ ok: false, error: new Error("no document reference") });
    return liveCall.then(function (live) {
      if (obsolete(loadToken)) return null;
      var doc = live.ok ? live.value : null;
      if (doc && typeof doc.content === "string") {
        apply(doc.content, "", loadToken);
        return null;
      }
      return settle(A.api.getRevision(record.id)).then(function (bound) {
        if (obsolete(loadToken)) return null;
        var revision = bound.ok && bound.value ? bound.value.revision : null;
        if (revision && typeof revision.content === "string") {
          apply(revision.content, t("approvals-edit-source-bound",
            "Showing the revision captured with this approval; the live document could not be read."), loadToken);
          return null;
        }
        unavailable(loadToken);
        return null;
      });
    });
  }

  function open(trigger) {
    var record = A.state.record;
    if (!record || record.status === "published" || record.status === "invalidated") {
      return Promise.resolve(null);
    }
    var d = dialog();
    if (!d) return Promise.resolve(null);
    token += 1;
    editor = {
      id: record.id,
      baseHash: record.version_hash || "",
      title: record.title || record.doc_id || record.id,
      original: "",
      available: false,
      busy: false,
      opener: trigger || document.activeElement || null,
      token: token
    };
    var title = document.getElementById("apprEditTitle");
    if (title) title.textContent = t("approvals-edit-title", "Edit content");
    var label = document.getElementById("apprEditRecord");
    if (label) label.textContent = editor.title;
    var revision = document.getElementById("apprEditRevision");
    if (revision) {
      revision.textContent = format("approvals-edit-revision", "Editing revision {hash}",
        { hash: shortHash(editor.baseHash) });
    }
    var impact = document.getElementById("apprEditImpact");
    if (impact) {
      var draft = record.status === "draft";
      impact.textContent = draft
        ? t("approvals-edit-impact-draft",
          "Saving updates this draft's bound revision. The route is unchanged.")
        : t("approvals-edit-impact-routed",
          "Saving invalidates this approval: the current review and signatures no longer apply. The route must be rebuilt before anyone decides again.");
      impact.className = "gb-appr-rev-warning" + (draft ? " gb-appr-impact-draft" : "");
    }
    var box = contentBox();
    if (box) { box.value = ""; box.disabled = true; }
    hint("");
    note(t("approvals-edit-loading", "Loading the document content…"), false);
    setBusy(false);
    show(d);
    return load(record, editor.token);
  }

  function save(event) {
    if (event && typeof event.preventDefault === "function") event.preventDefault();
    if (!editor || editor.busy || !editor.available) return Promise.resolve(null);
    var box = contentBox();
    var text = box ? box.value : "";
    if (!text.trim()) {
      note(t("approvals-edit-required", "Content cannot be empty."), true);
      if (box && typeof box.focus === "function") box.focus();
      return Promise.resolve(null);
    }
    if (text === editor.original) {
      note(t("approvals-edit-unchanged", "No changes to save."), false);
      if (box && typeof box.focus === "function") box.focus();
      return Promise.resolve(null);
    }
    var id = editor.id;
    var base = editor.baseHash;
    var saveToken = editor.token;
    editor.busy = true;
    setBusy(true);
    note(t("approvals-edit-saving", "Saving content…"), false);
    return A.api.getApproval(id).then(function (payload) {
      if (obsolete(saveToken)) return null;
      var fresh = payload && payload.approval;
      if (!fresh || A.state.selectedId !== id || (fresh.version_hash || "") !== base) {
        editor.busy = false;
        setBusy(false);
        note(t("approvals-edit-revision-changed",
          "The approval changed while you were editing. Your text is preserved; cancel and reopen the editor before saving."), true);
        return null;
      }
      return A.api.updateContent(id, { content: text }).then(function (result) {
        if (obsolete(saveToken)) return null;
        var updated = result && result.approval;
        close();
        if (updated && updated.status === "invalidated") {
          A.setStatus(t("approvals-msg-invalidated"));
        } else {
          A.setStatus(t("approvals-edit-saved", "Content saved."));
        }
        if (A.events && typeof A.events.refresh === "function") return A.events.refresh();
        A.render.renderAll();
        return null;
      });
    }).catch(function (err) {
      if (obsolete(saveToken)) return null;
      editor.busy = false;
      setBusy(false);
      note(format("approvals-edit-failed", "The content was not saved: {error}. Your edit is preserved.", {
        error: err && err.message ? err.message : String(err)
      }), true);
      var retained = contentBox();
      if (retained) {
        retained.value = text;
        if (typeof retained.focus === "function") retained.focus();
      }
      return null;
    });
  }

  function requestClose(event) {
    event.preventDefault();
    // A save already on the wire must be allowed to report its outcome; closing
    // now would hide whether the change was applied.
    if (editor && editor.busy) return;
    close();
  }

  function bind() {
    var d = dialog();
    if (!d) return;
    var form = document.getElementById("apprEditForm");
    if (form) form.addEventListener("submit", save);
    var saveBtn = saveButton();
    if (saveBtn) saveBtn.addEventListener("click", save);
    var cancel = cancelButton();
    if (cancel) cancel.addEventListener("click", requestClose);
    d.addEventListener("cancel", requestClose);
    window.addEventListener("gb:approvals:selected", function (event) {
      if (editor && event && event.detail && event.detail.id !== editor.id) close();
    });
  }

  bind();

  A.edit = { open: open, close: close, save: save, state: function () { return editor; } };
})();
