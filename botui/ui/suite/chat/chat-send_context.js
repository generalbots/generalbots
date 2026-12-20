"use strict";

function gbChatAskContextLine(draft) {
  try {
    if (!draft && window.GBChatAskAbout && typeof window.GBChatAskAbout.review === "function") {
      draft = window.GBChatAskAbout.review();
    }
    if (!draft || !draft.context) return "";
    var template = typeof gbT === "function"
      ? gbT("entity-chat-context", "Context: {context}", { context: draft.context })
      : "Context: {context}";
    return String(template == null ? "Context: {context}" : template).replace(
      /\{\s*\$?\s*context\s*\}/g, function () { return String(draft.context); });
  } catch (e) { return ""; }
}
window.gbChatAskContextLine = gbChatAskContextLine;
