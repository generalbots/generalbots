"use strict";
/*
 * KYC signature workflow (#3600): document context, draft retention, the
 * explicit review of the exact document revision and the single submission.
 * The canvas engine lives in kyc-signature-pad.js; this file never lets a
 * cancellation, a tab switch or an interrupted request submit anything.
 */
(function (global) {
  var opts = null;
  var engine = null;
  var area = null;
  var doc = null;
  var activeKey = null;
  var drafts = {};
  var reviewOpen = false;
  var reviewSnapshot = null;
  var submitting = false;
  var bound = false;

  var FALLBACK = {
    ready: "Ready — no signature recorded yet.",
    drawing: "Draft in progress — nothing submitted.",
    review: "Review required — confirm the exact document revision before signing.",
    submitting: "Submitting signature…",
    submitted: "Signature submitted successfully.",
    error: "Nothing was submitted. Your draft is preserved; check the connection and try again.",
    restored: "Draft restored for this document — nothing submitted."
  };

  function t(key, fallback) {
    return typeof global.gbT === "function" ? global.gbT(key, fallback) : fallback;
  }

  function byId(id) {
    return global.document ? global.document.getElementById(id) : null;
  }

  function setText(id, value) {
    var el = byId(id);
    if (el) el.textContent = value == null ? "" : String(value);
  }

  function setHidden(id, hidden) {
    var el = byId(id);
    if (el) el.hidden = !!hidden;
  }

  function docKey(value) {
    if (!value) return "";
    var key = value.id != null ? value.id : value.document_id;
    return key == null ? "" : String(key);
  }

  function documentName(value) {
    if (!value) return t("kyc-signature-no-document", "No document is selected.");
    return value.document_name || value.name || value.title ||
      (t("kyc-signature-review-document", "Document") + " " +
        (value.document_id != null ? value.document_id : (value.id != null ? value.id : "")));
  }

  function documentRevision(value) {
    if (!value) return "—";
    var fields = ["revision", "document_revision", "version", "document_version",
      "checksum", "sha256", "updated_at", "document_id", "id"];
    for (var i = 0; i < fields.length; i += 1) {
      var candidate = value[fields[i]];
      if (candidate != null && String(candidate) !== "") return String(candidate);
    }
    return "—";
  }

  function documentSigner(value) {
    if (!value) return "—";
    return value.signer || value.signer_name || value.signer_email || "—";
  }

  function methodLabel(key) {
    if (key === "mixed") return t("kyc-signature-method-mixed", "Drawn and keyboard");
    if (key === "keyboard") return t("kyc-signature-method-keyboard", "Keyboard");
    return t("kyc-signature-method-draw", "Drawn");
  }

  function setStatus(kind) {
    var el = byId("kyc-signature-status");
    if (!el) return;
    el.textContent = t("kyc-signature-status-" + kind, FALLBACK[kind] || FALLBACK.ready);
    el.setAttribute("data-state", kind);
  }

  function hasDraft() {
    if (engine && engine.hasStrokes()) return true;
    return Object.keys(drafts).some(function (key) { return (drafts[key] || []).length > 0; });
  }

  function updateControls() {
    var has = !!(engine && engine.hasStrokes());
    var undo = byId("kyc-signature-undo");
    var clearBtn = byId("kyc-signature-clear");
    var submit = byId("kyc-signature-submit");
    if (undo) undo.disabled = !has;
    if (clearBtn) clearBtn.disabled = !has;
    if (submit) submit.disabled = !has || reviewOpen || submitting;
    var confirm = byId("kyc-signature-review-confirm");
    var confirmBtn = byId("kyc-signature-review-submit");
    if (confirmBtn) confirmBtn.disabled = !confirm || !confirm.checked || submitting;
  }

  function ask(message, onYes) {
    if (global.GBModal && typeof global.GBModal.confirm === "function") {
      global.GBModal.confirm(message, onYes);
      return;
    }
    if (typeof global.confirm === "function" && global.confirm(message)) onYes();
  }

  function onPadChange(info) {
    updateControls();
    if (reviewOpen || submitting) return;
    if (info.drawing || info.hasStrokes) setStatus("drawing");
    else setStatus("ready");
  }

  function ensure() {
    if (engine) return engine;
    var canvas = byId("kyc-signature-canvas");
    if (!canvas || !global.KYCSignaturePad) return null;
    area = byId("kyc-signature-pad-area");
    engine = global.KYCSignaturePad.create(canvas, { onChange: onPadChange });
    if (!bound) {
      bound = true;
      var confirm = byId("kyc-signature-review-confirm");
      if (confirm) confirm.addEventListener("change", updateControls);
      var confirmBtn = byId("kyc-signature-review-submit");
      if (confirmBtn) confirmBtn.addEventListener("click", confirmReview);
      var backBtn = byId("kyc-signature-review-back");
      if (backBtn) backBtn.addEventListener("click", backToSigning);
      global.addEventListener("beforeunload", function (event) {
        if (hasDraft()) {
          event.preventDefault();
          event.returnValue = "";
        }
      });
    }
    return engine;
  }

  function stashDraft() {
    if (activeKey && engine && engine.hasStrokes()) {
      drafts[activeKey] = engine.getStrokes();
    }
  }

  function hidePad() {
    if (area) area.hidden = true;
    setHidden("kyc-signature-review", true);
    reviewOpen = false;
    reviewSnapshot = null;
    submitting = false;
    if (engine) engine.setDisabled(true);
    updateControls();
  }

  function open(value) {
    if (!ensure()) return false;
    var key = docKey(value);
    if (key !== activeKey) {
      stashDraft();
      activeKey = key;
      engine.setStrokes(drafts[key] || []);
    }
    doc = value || {};
    reviewOpen = false;
    reviewSnapshot = null;
    submitting = false;
    if (area) area.hidden = false;
    setHidden("kyc-signature-review", true);
    engine.setDisabled(false);
    setText("kyc-signature-document-name", documentName(doc));
    setText("kyc-signature-document-revision", documentRevision(doc));
    setStatus(engine.hasStrokes() ? "restored" : "ready");
    updateControls();
    engine.resize();
    engine.focus();
    return true;
  }

  function clear() {
    if (!engine || submitting || reviewOpen || !engine.hasStrokes()) return;
    function doClear() {
      engine.clear();
      if (activeKey) drafts[activeKey] = [];
      updateControls();
      setStatus("ready");
    }
    ask(t("kyc-signature-clear-confirm",
      "Discard this signature draft? It has not been submitted."), doClear);
  }

  function undo() {
    if (engine) engine.undo();
  }

  function cancel() {
    if (submitting) return;
    function close() {
      stashDraft();
      hidePad();
    }
    if (engine && engine.hasStrokes()) {
      ask(t("kyc-signature-leave-confirm",
        "Close the signature pad? Your draft is kept and nothing is submitted."), close);
    } else {
      close();
    }
  }

  function fillReview(revision, method) {
    setText("kyc-signature-review-document-value", documentName(doc));
    setText("kyc-signature-review-revision-value", revision);
    setText("kyc-signature-review-signer-value", documentSigner(doc));
    setText("kyc-signature-review-method-value", method);
  }

  function requestReview() {
    if (!engine || submitting) return false;
    if (reviewOpen) return true;
    engine.finish();
    if (!engine.hasStrokes()) {
      if (opts && typeof opts.feedback === "function") {
        opts.feedback(t("kyc-signature-draw-required",
          "Add your signature before continuing to review."), "error");
      }
      engine.focus();
      return false;
    }
    var revision = documentRevision(doc);
    var method = engine.methodKey();
    reviewSnapshot = {
      key: activeKey,
      image: engine.toDataURL(),
      revision: revision,
      method: method,
      strokes: engine.getStrokes()
    };
    fillReview(revision, methodLabel(method));
    var confirm = byId("kyc-signature-review-confirm");
    if (confirm) confirm.checked = false;
    reviewOpen = true;
    setHidden("kyc-signature-review", false);
    engine.setDisabled(true);
    setStatus("review");
    updateControls();
    var title = byId("kyc-signature-review-title");
    if (title && title.focus) {
      if (!title.hasAttribute("tabindex")) title.setAttribute("tabindex", "-1");
      title.focus();
    }
    return true;
  }

  function backToSigning() {
    if (submitting) return;
    reviewOpen = false;
    reviewSnapshot = null;
    setHidden("kyc-signature-review", true);
    engine.setDisabled(false);
    setStatus(engine.hasStrokes() ? "drawing" : "ready");
    updateControls();
    engine.focus();
  }

  async function confirmReview() {
    if (!reviewOpen || !reviewSnapshot || submitting) return;
    var confirm = byId("kyc-signature-review-confirm");
    if (!confirm || !confirm.checked) return;
    if (!opts || typeof opts.submit !== "function") return;
    submitting = true;
    updateControls();
    setStatus("submitting");
    try {
      var result = await opts.submit({
        id: reviewSnapshot.key,
        doc: doc,
        revision: reviewSnapshot.revision,
        method: reviewSnapshot.method,
        signature: reviewSnapshot.image,
        reviewed: true,
        strokes: reviewSnapshot.strokes
      });
      if (!result) {
        submitting = false;
        updateControls();
        setStatus("error");
        return;
      }
      engine.clear();
      if (activeKey) drafts[activeKey] = [];
      reviewSnapshot = null;
      setStatus("submitted");
      submitting = false;
      setHidden("kyc-signature-review", true);
      reviewOpen = false;
      updateControls();
      if (typeof opts.onSigned === "function") opts.onSigned(doc, result);
      global.setTimeout(function () { hidePad(); }, 1200);
    } catch (err) {
      submitting = false;
      updateControls();
      setStatus("error");
    }
  }

  var api = {
    init: function (options) {
      opts = options || {};
      ensure();
      return api;
    },
    open: open,
    clear: clear,
    undo: undo,
    cancel: cancel,
    requestReview: requestReview,
    backToSigning: backToSigning,
    confirmReview: confirmReview,
    isOpen: function () { return !!(area && !area.hidden); }
  };

  global.KYCSignature = api;
})(window);
