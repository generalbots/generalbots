"use strict";

var h = require("./00_harness");

var SHARE_UI = "botui/ui/suite/js/collab-share.js";
var LINK_DTO = "botserver/src/main_module/routes/collab_routes/dto.rs";
var LINK_PERMISSIONS = "botserver/src/main_module/routes/collab_routes/links.rs";
var SHARED_LINK = "botserver/crates/botdocs/src/shared_link.rs";
var EXPORT_HANDLERS = "botserver/crates/botdocs/src/handlers_api/export.rs";

function contains(relPath, needle, msg) {
  h.assert(
    h.readRepo(relPath).indexOf(needle) !== -1,
    (msg || "source must contain") + " <" + needle + "> in " + relPath
  );
}

function between(relPath, startMarker, endMarker) {
  var src = h.readRepo(relPath);
  var start = src.indexOf(startMarker);
  h.assert(start !== -1, "missing start marker <" + startMarker + "> in " + relPath);
  var end = src.indexOf(endMarker, start + startMarker.length);
  h.assert(end !== -1, "missing end marker <" + endMarker + "> in " + relPath);
  var span = src.slice(start, end);
  h.assert(span.length > 0, "empty source span between <" + startMarker + "> and <" + endMarker + ">");
  return span;
}

function absent(span, tokens, what) {
  tokens.forEach(function (token) {
    h.assert(
      span.indexOf(token) === -1,
      (what || "gap") + " must still be absent: found <" + token + "> :: <" + span.slice(0, 200) + ">"
    );
  });
}

h.knownBug("generic share dialog has no built-in expiry/password/domain/watermark/download controls; Docs adds expiry via an adapter", function () {
  contains("botui/ui/suite/docs/modules/15_readonly.js", "expires_in_hours", "Docs adapter sends the supported expiry field");
  contains(SHARE_UI, "function createLink() {", "createLink is shipped");
  contains(SHARE_UI, 'id="gbs-create-link"', "the Create-link button is shipped");
  contains(SHARE_UI, 'id="gbs-link-role"', "the link-role selector is shipped");

  var mint = between(SHARE_UI, "function createLink() {", "\n  function revokeLink(");
  [
    'api("/api/collab/links", {',
    'method: "POST",',
    "resource_type: state.resourceType,",
    "resource_id: state.resourceId,",
    "role: role"
  ].forEach(function (marker) {
    h.assert(mint.indexOf(marker) !== -1,
      "mint POST must still carry <" + marker + "> :: <" + mint + ">");
  });

  contains(LINK_DTO, "pub expires_in_hours: Option<i64>,", "backend LinkBody accepts an expiry");
  contains(LINK_PERMISSIONS, ".expires_in_hours", "backend reads the requested expiry");

  absent(mint, [
    "expires_in_hours", "expires_at", "expiry", "expires", "password",
    "watermark", "allow_download", "allowlist", "domain_allow", "domain-allow"
  ], "link-policy fields in the mint POST");

  var ui = h.readRepo(SHARE_UI);
  absent(ui, [
    "gbs-expiry", "gbs-password", "gbs-domain", "gbs-watermark", "gbs-download",
    "expires_in_hours", "expires_at", "password", "watermark", "allow_download",
    "domain_allowlist", "domain-allowlist"
  ], "link-policy controls in the share dialog");
});

h.knownBug("shared-link capability endpoint reads by link owner only with no identity/org scope and no decide()", function () {
  contains(SHARED_LINK, "pub async fn handle_shared_document(", "shared-document route is shipped");
  contains(SHARED_LINK, "async fn load_link(", "token lookup is shipped");
  contains(SHARED_LINK, "FROM resource_links WHERE token = $1", "lookup is keyed by token alone");
  contains(SHARED_LINK, "resolve_owner(&state, &link)", "namespace comes from the link owner");
  contains(SHARED_LINK, "load_document_from_drive(&state, &owner_id, &link.resource_id)",
    "content is loaded from the link owner's namespace");

  var handler = between(SHARED_LINK, "pub async fn handle_shared_document(", "async fn load_link(");
  var lookup = between(SHARED_LINK, "async fn load_link(", "/// Owner namespace of the linked document.");
  var noScope = [
    "decide(", "principal", "org_id", "organization_id", "AuthenticatedUser",
    "DocUser", "grantee_id", "grantee_type"
  ];
  absent(handler, noScope, "principal org scope / decide() in the shared route");
  absent(lookup, noScope.concat(["AND owner_id", "AND org_id"]), "principal org scope in the token lookup");
  absent(h.readRepo(SHARED_LINK), ["decide(", "principal", "org_id"], "any ACL decision in shared_link.rs");
});

h.staticTest("export handlers gate by role before loading any document", function () {
  var FORMATS = ["pdf", "docx", "odt", "md", "html", "txt"];
  h.assert(h.readRepo(EXPORT_HANDLERS).indexOf("export_decision(") !== -1,
    "export gate is shipped");
  FORMATS.forEach(function (fmt) {
    contains(EXPORT_HANDLERS, "pub async fn handle_export_" + fmt + "(", "export handler " + fmt + " is shipped");
  });
  var loader = between(EXPORT_HANDLERS, "fn load_export_document(", "pub async fn handle_export_md(");
  h.assert(loader.indexOf("export_decision(") !== -1, "loader invokes the role gate");
  h.assert(loader.indexOf("load_document_from_drive(") !== -1, "loader still loads the document");
  h.assert(loader.indexOf("export_decision(") < loader.indexOf("load_document_from_drive("),
    "role gate must precede document load :: <" + loader.slice(0, 500) + ">");
});
