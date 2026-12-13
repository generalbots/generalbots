"use strict";
(function () {
  var A = window.GBApprovals;
  if (!A) return;
  var controller = null;

  function shortHash(hash) {
    return hash ? String(hash).substring(0, 12) : "—";
  }

  function stepTitle(record) {
    var step = record.route && record.route[record.current_step];
    return step ? (step.title || step.id || "—") : "—";
  }

  function context(record) {
    return A.format("approvals-chat-context", {
      title: record.title || record.doc_id || record.id,
      id: record.id,
      doc: record.doc_id || "—",
      revision: shortHash(record.version_hash),
      status: A.statusLabel(record.status),
      step: stepTitle(record)
    });
  }

  function update(record) {
    if (!controller) return;
    if (!record || !record.id) {
      controller.update({ context: "", entity: { type: "approval", id: "", name: "" } });
      return;
    }
    controller.update({
      entity: { type: "approval", id: record.id, name: record.title || record.doc_id },
      context: context(record),
      question: A.t("approvals-chat-question", "Summarize changes and outstanding conditions.")
    });
  }

  function init() {
    var host = document.getElementById("apprChatContext");
    if (!host || !window.GBEntityChat ||
        typeof window.GBEntityChat.attach !== "function") return;
    if (!controller) {
      controller = window.GBEntityChat.attach(host, {
        id: "approval",
        entity: { type: "approval", id: "", name: "" },
        context: "",
        question: A.t("approvals-chat-question", "Summarize changes and outstanding conditions.")
      });
    }
    window.addEventListener("gb:approvals:selected", function (event) {
      update(event.detail);
    });
    update(A.state.record);
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", init, { once: true });
  } else {
    init();
  }

  A.chat = { init: init, update: update };
})();
