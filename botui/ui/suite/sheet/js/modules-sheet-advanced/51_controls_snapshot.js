"use strict";

// Signed workbook snapshot (#3198).
//
// The record used to be `{ hash, when, localOnly: true }` in localStorage,
// hashed with a 32-bit FNV-1a: a local flag that anyone could forge. The server
// now signs the workbook rules, stores the record with the workbook and answers
// `valid` / `invalid` on demand, so the badge shows the server's verdict.
//
// The pure `payload`/`create`/`verify` helpers are kept for the unsaved-book
// case only (there is no server id yet): they are never presented as security,
// and the buttons below ask the server as soon as the workbook has an id.

(function () {
  var C = window.SheetControls;

  function payload() {
    var state = C.state();
    return JSON.stringify({
      protection: state.protection,
      inputs: state.inputs,
      acl: state.acl,
      classification: state.classification,
      links: state.links,
      auditEntries: state.audit.entries,
    });
  }

  function has() {
    var snapshot = C.state().snapshot;
    return Boolean(snapshot && (snapshot.signature || snapshot.hash));
  }

  // Unsaved-workbook fallback: a deterministic local digest, never a signature.
  function create() {
    var hash = C.hash(payload());
    C.mutate(function (state) {
      state.snapshot = { hash: hash, when: new Date().toISOString(), localOnly: true };
    });
    return hash;
  }

  function verify() {
    var snapshot = C.state().snapshot;
    if (!snapshot || !snapshot.hash) return false;
    return C.hash(payload()) === snapshot.hash;
  }

  function statusKey() {
    if (!has()) return "sheet-ctrl-snap-missing";
    return verify() ? "sheet-ctrl-snap-match" : "sheet-ctrl-snap-tampered";
  }

  function api() {
    return window.SheetControlsApi || null;
  }

  function canUseServer() {
    return typeof C.sheetId === "function" && C.sheetId() !== "current";
  }

  function signatureText(record) {
    var signature = record && record.signature ? String(record.signature) : "";
    if (!signature) return "";
    return signature.slice(0, 16) + "\u2026";
  }

  function createOnServer(ctx) {
    var client = api();
    if (!client || typeof client.createSnapshot !== "function") {
      status(ctx, C.t("sheet-ctrl-snap-offline",
        "The server did not answer; a server signature is required."), true);
      return Promise.resolve({ ok: false, offline: true });
    }
    return client.createSnapshot(C.sheetId()).then(function (result) {
      if (result && result.ok && result.body) {
        C.apply(result.body);
        var record = C.state().snapshot || {};
        status(ctx, C.t("sheet-ctrl-snap-created", "Snapshot signed by the server: {signature}", {
          signature: signatureText(record),
        }), false);
      } else {
        status(ctx, refusal(result, "sheet-ctrl-snap-create-error",
          "The snapshot could not be created: {code}"), true);
      }
      return result;
    });
  }

  function verifyOnServer(ctx) {
    var client = api();
    if (!client || typeof client.verifySnapshot !== "function") {
      status(ctx, C.t("sheet-ctrl-snap-offline",
        "The server did not answer; a server signature is required."), true);
      return Promise.resolve({ ok: false, offline: true });
    }
    return client.verifySnapshot(C.sheetId()).then(function (result) {
      if (result && result.ok && result.body) {
        var body = result.body;
        if (body.valid) {
          status(ctx, C.t("sheet-ctrl-snap-valid",
            "Signature is valid for the current policy."), false);
        } else if (body.reason === "missing") {
          status(ctx, C.t("sheet-ctrl-snap-missing", "No server snapshot yet."), true);
        } else {
          status(ctx, C.t("sheet-ctrl-snap-invalid",
            "Signature does not match the current policy."), true);
        }
        if (body.stored) {
          C.mutate(function (state) { state.snapshot = body.stored; });
        }
      } else {
        status(ctx, refusal(result, "sheet-ctrl-snap-verify-error",
          "The snapshot could not be verified: {code}"), true);
      }
      return result;
    });
  }

  function refusal(result, key, fallback) {
    if (result && result.offline) {
      return C.t("sheet-ctrl-snap-offline",
        "The server did not answer; a server signature is required.");
    }
    var code = result && result.code ? String(result.code) : "unknown";
    return C.t(key, fallback, { code: code });
  }

  function status(ctx, message, isError) {
    if (ctx && typeof ctx.setStatus === "function") ctx.setStatus(message, isError);
  }

  function badgeText() {
    var record = C.state().snapshot;
    if (!record || (!record.signature && !record.hash)) {
      return C.t("sheet-ctrl-snap-missing", "No server snapshot yet.");
    }
    var label = C.t("sheet-ctrl-snap-signature", "Signature");
    return label + ": " + (record.signature ? signatureText(record) : String(record.hash));
  }

  function render(container, ctx) {
    var doc = container.ownerDocument || document;
    function make(tag, className, text) {
      var node = doc.createElement(tag);
      if (className) node.className = className;
      if (text != null) node.textContent = text;
      return node;
    }
    var grid = make("div", "ss-ctrl-form");
    var note = make("p", "ss-ctrl-scope-note", C.t("sheet-ctrl-snap-note",
      "Signed by the server and stored with the workbook; verification compares the stored signature with the current policy."));
    note.setAttribute("data-i18n", "sheet-ctrl-snap-note");
    grid.appendChild(note);

    var badge = make("div", "ss-ctrl-snapshot-badge");
    badge.id = "ss-ctrl-snapshot-badge";
    badge.setAttribute("role", "status");
    badge.setAttribute("aria-live", "polite");
    badge.textContent = badgeText();
    grid.appendChild(badge);

    var actions = make("div", "ss-ctrl-actions");
    var createButton = make("button", "ss-ctrl-button", C.t("sheet-ctrl-snap-create", "Create snapshot"));
    createButton.type = "button";
    createButton.id = "ss-ctrl-snap-create";
    createButton.setAttribute("data-i18n", "sheet-ctrl-snap-create");
    var verifyButton = make("button", "ss-ctrl-button", C.t("sheet-ctrl-snap-verify", "Verify snapshot"));
    verifyButton.type = "button";
    verifyButton.id = "ss-ctrl-snap-verify";
    verifyButton.setAttribute("data-i18n", "sheet-ctrl-snap-verify");
    actions.appendChild(createButton);
    actions.appendChild(verifyButton);
    grid.appendChild(actions);
    container.appendChild(grid);

    if (!canUseServer()) {
      var unsaved = make("p", "ss-ctrl-scope-note", C.t("sheet-ctrl-snap-unsaved",
        "Save the workbook before creating a server snapshot."));
      unsaved.setAttribute("data-i18n", "sheet-ctrl-snap-unsaved");
      grid.appendChild(unsaved);
    }

    function refresh() {
      badge.textContent = badgeText();
    }
    refresh();

    createButton.addEventListener("click", function () {
      createOnServer(ctx).then(refresh);
    });
    verifyButton.addEventListener("click", function () {
      verifyOnServer(ctx).then(refresh);
    });
  }

  window.SheetControlsSnapshot = {
    payload: payload,
    has: has,
    create: create,
    verify: verify,
    statusKey: statusKey,
    createOnServer: createOnServer,
    verifyOnServer: verifyOnServer,
    render: render,
  };
})();
