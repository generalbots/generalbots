"use strict";

function gbChatAskIdentity(draft) {
  if (!draft) return null;
  var identity = {};
  [["projectId", "project_id"], ["projectName", "project_name"], ["branch", "branch"], ["file", "file"]]
    .forEach(function (pair) {
      var value = draft[pair[0]] == null ? "" : String(draft[pair[0]]).trim();
      if (value) identity[pair[1]] = value;
    });
  return Object.keys(identity).length ? identity : null;
}

function gbChatAskContextHasIdentity(draft) {
  if (!draft) return true;
  var text = String(draft.context || "");
  if (!text) return false;
  var checks = [draft.projectId, draft.branch, draft.file].filter(function (value) {
    return value != null && String(value).trim() !== "";
  });
  for (var i = 0; i < checks.length; i += 1) {
    if (text.indexOf(String(checks[i]).trim()) === -1) return false;
  }
  return true;
}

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

function gbChatAskPreparedContent(content, draft) {
  var value = String(content == null ? "" : content);
  var context = gbChatAskContextLine(draft);
  if (!context) return { content: value, context: "", added: false };
  if (value && draft && draft.context && value.indexOf(String(draft.context)) !== -1) {
    return { content: value, context: context, added: false };
  }
  return {
    content: value ? context + "\n" + value : context,
    context: context,
    added: true
  };
}

window.gbChatAskIdentity = gbChatAskIdentity;
window.gbChatAskContextHasIdentity = gbChatAskContextHasIdentity;
window.gbChatAskContextLine = gbChatAskContextLine;
window.gbChatAskPreparedContent = gbChatAskPreparedContent;
