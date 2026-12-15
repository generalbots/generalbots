"use strict";
(function (window) {
  function T(key, fallback, params) {
    return window.gbT ? window.gbT(key, fallback, params) : fallback;
  }

  var CSS_ID = "gb-collab-share-css";
  var overlay = null;
  var state = { resourceType: null, resourceId: null, key: null, title: "Share", links: [], instance: 0 };
  var draftRevision = 0, refreshSeq = 0, pendingGrants = Object.create(null);

  function ensureCss() {
    if (document.getElementById(CSS_ID)) return;
    var css = [
      "#gb-share-overlay{position:fixed;inset:0;background:var(--id-overlay-heavy);z-index:var(--z-blocker);display:none;align-items:center;justify-content:center;}",
      "#gb-share-overlay.gbs-open{display:flex;}#gb-share-dialog{width:440px;max-width:94vw;background:var(--id-surface-solid);border:1px solid var(--id-line);",
      "border-radius:var(--id-radius-control);box-shadow:var(--id-shadow-float);display:flex;flex-direction:column;max-height:88vh;font-family:var(--id-font-sans);}",
      "#gb-share-dialog .gbs-header{display:flex;align-items:center;gap:8px;padding:14px 16px;border-bottom:1px solid var(--id-line);background:var(--id-fill);border-radius:var(--id-radius-control) var(--id-radius-control) 0 0;}",
      "#gb-share-dialog .gbs-title{flex:1;color:var(--id-ink);font-size:15px;font-weight:600;}#gb-share-dialog .gbs-close{background:none;border:none;color:var(--id-muted);font-size:20px;",
      "line-height:1;cursor:pointer;padding:0 4px;}#gb-share-dialog .gbs-body{flex:1;overflow-y:auto;padding:14px 16px;display:flex;flex-direction:column;gap:12px;}",
      "#gb-share-dialog .gbs-row{display:flex;gap:6px;}#gb-share-dialog input,#gb-share-dialog select{flex:1;background:var(--id-paper);",
      "border:1px solid var(--id-line);border-radius:var(--id-radius-sm);color:var(--id-ink);padding:7px 10px;font-size:13px;}#gb-share-dialog .gbs-btn{background:var(--id-accent);color:var(--id-on-accent);border:none;border-radius:var(--id-radius-sm);",
      "padding:7px 12px;font-size:13px;font-weight:600;cursor:pointer;white-space:nowrap;}#gb-share-dialog .gbs-btn:hover{background:var(--id-accent-hover);}",
      "#gb-share-dialog .gbs-btn.gbs-ghost{background:var(--id-fill);border:1px solid var(--id-line);color:var(--id-text);}#gb-share-dialog .gbs-btn.gbs-ghost:hover{background:var(--id-hover-bg);}",
      "#gb-share-dialog .gbs-section{color:var(--id-muted);font-size:11px;font-weight:600;text-transform:uppercase;letter-spacing:.04em;}",
      "#gb-share-dialog .gbs-item{display:flex;align-items:center;gap:8px;padding:6px 0;border-bottom:1px solid var(--id-line-soft);}",
      "#gb-share-dialog .gbs-item-name{flex:1;color:var(--id-ink);font-size:13px;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;}",
      "#gb-share-dialog .gbs-item-role{color:var(--id-accent-text);font-size:12px;}#gb-share-dialog .gbs-item-remove{background:none;border:none;color:var(--id-muted);font-size:16px;",
      "cursor:pointer;padding:0 4px;}#gb-share-dialog .gbs-item-remove:hover{color:var(--id-danger-text);}",
      "#gb-share-dialog .gbs-link{display:flex;align-items:center;gap:8px;background:var(--id-fill);border:1px solid var(--id-line);border-radius:var(--id-radius-sm);padding:6px 8px;}",
      "#gb-share-dialog .gbs-link-text{flex:1;color:var(--id-text);font-size:12px;font-family:var(--id-font-mono);overflow:hidden;text-overflow:ellipsis;white-space:nowrap;}",
      "#gb-share-dialog .gbs-error{color:var(--id-danger-text);font-size:12px;}#gb-share-dialog .gbs-hint{color:var(--id-muted);font-size:12px;}",
      "#gb-share-dialog .gbs-warning{background:var(--id-warn-soft);border:1px solid color-mix(in srgb, var(--id-warn) 50%, transparent);border-radius:var(--id-radius-sm);padding:10px 12px;color:var(--id-warn-text);font-size:12px;line-height:1.5;display:none;}",
      "#gb-share-dialog .gbs-warning strong{display:block;color:var(--id-warn);font-size:12px;margin-bottom:4px;}#gb-share-dialog .gbs-warning-actions{display:flex;gap:8px;flex-wrap:wrap;margin-top:8px;}",
      "#gb-share-dialog .gbs-warning-actions button{background:var(--id-warn-soft);border:1px solid color-mix(in srgb, var(--id-warn) 55%, transparent);border-radius:var(--id-radius-sm);color:var(--id-warn);font-size:12px;padding:5px 10px;cursor:pointer;}"
    ].join("");
    var style = document.createElement("style");
    style.id = CSS_ID;
    style.textContent = css;
    document.head.appendChild(style);
  }

  function esc(s) { return String(s).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;").replace(/'/g, "&#39;"); }

  function roleLabel(role) { return T("role-" + role, role); }

  function token() {
    try { return localStorage.getItem("gb-access-token") || sessionStorage.getItem("gb-access-token") || ""; } catch (_) { return ""; }
  }

  function api(endpoint, options) {
    var headers = { "Content-Type": "application/json" };
    var t = token();
    if (t) headers["Authorization"] = "Bearer " + t;
    return fetch(endpoint, Object.assign({ headers: headers }, options || {}))
      .then(function (res) {
        return res.json().catch(function () { return { error: res.statusText }; })
          .then(function (body) {
            if (!res.ok) throw new Error(body.error ||
              T("share-request-failed", "Request failed (" + res.status + ")", { status: res.status }));
            return body;
          });
      });
  }

  function sharingConfig() {
    var cfg = window.productConfig || {};
    var ownDomain = String(
      window.GB_PUBLIC_BASE_URL || cfg.public_base_url || cfg.publicBaseUrl || cfg.public_url || ""
    ).trim().replace(/\/+$/, "");
    var p2p = false;
    try {
      p2p = localStorage.getItem("gb_peer_network_mode") === "p2p";
    } catch (_) {   }
    var peer = cfg.peer || {};
    if (peer.enabled === true) p2p = true;
    var relay = (peer && peer.relay) || window.GB_PEER_RELAY || "";
    var host = String(window.location.hostname || "").toLowerCase();
    var loopback = host === "localhost" || host === "127.0.0.1" || host === "::1" || host === "[::1]";
    var linkBase = ownDomain || (loopback ? "" : window.location.origin);
    return {
      ownDomain: ownDomain,
      p2p: p2p,
      relay: relay,
      linkBase: linkBase,
      viable: !!linkBase,
    };
  }

  function openSettings() {
    if (window.openDeepLink) { window.openDeepLink("settings", {}); return; }
    window.location.href = "/settings";
  }

  function renderSharingWarning() {
    var box = document.getElementById("gbs-config-warning");
    if (!box) return;
    var cfg = sharingConfig();
    if (cfg.viable) {
      box.style.display = "none";
      box.innerHTML = "";
      return;
    }
    box.style.display = "block";
    box.innerHTML =
      "<strong>" + esc(T("share-warning-title", "Shared links are not reachable yet")) + "</strong>" +
      esc(T("share-warning-body",
        "This installation is only reachable on localhost, so a link here opens nowhere. " +
        "Set up one of these first: enable P2P in Settings → Network, or point " +
        "Shared Links at your own domain.")) +
      '<div class="gbs-warning-actions">' +
      '<button type="button" data-settings="shared-links">' +
      esc(T("share-open-shared-links", "Open Shared Links")) + "</button>" +
      '<button type="button" data-settings="network">' +
      esc(T("share-open-network", "Open Network")) + "</button>" +
      "</div>";
    box.querySelectorAll("[data-settings]").forEach(function (btn) {
      btn.addEventListener("click", openSettings);
    });
  }

  function build() {
    ensureCss();
    if (overlay && overlay.parentNode) return overlay;
    overlay = document.createElement("div");
    overlay.id = "gb-share-overlay";
    overlay.innerHTML =
      '<div id="gb-share-dialog" role="dialog" aria-modal="true" aria-label="' +
        esc(T("action-share", "Share")) + '">' +
        '<div class="gbs-header">' +
          '<span class="gbs-title">' + esc(T("action-share", "Share")) + '</span>' +
          '<button class="gbs-close" title="' + esc(T("action-close", "Close")) + '">×</button>' +
        '</div>' +
        '<div class="gbs-body">' +
          '<div class="gbs-warning" id="gbs-config-warning" role="status"></div>' +
          '<div class="gbs-section">' + esc(T("share-invite-people", "Invite people")) + '</div>' +
          '<div class="gbs-row">' +
            '<input id="gbs-email" type="email" placeholder="' + esc(T("share-email-placeholder", "name@example.com")) + '" />' +
            '<select id="gbs-role">' +
              '<option value="editor">' + esc(roleLabel("editor")) + '</option>' +
              '<option value="commenter">' + esc(roleLabel("commenter")) + '</option>' +
              '<option value="viewer">' + esc(roleLabel("viewer")) + '</option>' +
            '</select>' +
            '<button class="gbs-btn" id="gbs-add">' + esc(T("action-add", "Add")) + '</button>' +
          '</div>' +
          '<div id="gbs-list"></div>' +
          '<div class="gbs-section">' + esc(T("share-anyone-with-link", "Anyone with the link")) + '</div>' +
          '<div class="gbs-row">' +
            '<select id="gbs-link-role">' +
              '<option value="viewer">' + esc(roleLabel("viewer")) + '</option>' +
              '<option value="commenter">' + esc(roleLabel("commenter")) + '</option>' +
              '<option value="editor">' + esc(roleLabel("editor")) + '</option>' +
            '</select>' +
            '<button class="gbs-btn gbs-ghost" id="gbs-create-link">' +
              esc(T("share-create-link", "Create link")) + '</button>' +
          '</div>' +
          '<div id="gbs-links"></div>' +
          '<div class="gbs-section">' + esc(T("share-anyone-with-link", "Anyone with the link")) + '</div>' +
          '<div class="gbs-row">' +
            '<input id="gbs-email-link-to" type="email" autocomplete="off" placeholder="' +
              esc(T("mail-placeholder-recipients", "Recipients")) + '" />' +
            '<button class="gbs-btn" id="gbs-email-link">' +
              esc(T("contacts-action-send-email", "Send Email")) + '</button>' +
          '</div>' +
          '<div class="gbs-section">' + esc(T("share-transfer-ownership", "Transfer ownership")) + '</div>' +
          '<div class="gbs-row">' +
            '<input id="gbs-new-owner" type="email" placeholder="' +
              esc(T("share-new-owner-placeholder", "new owner email")) + '" />' +
            '<button class="gbs-btn gbs-ghost" id="gbs-transfer">' +
              esc(T("share-transfer", "Transfer")) + '</button>' +
          '</div>' +
          '<div class="gbs-error" id="gbs-error" role="status" aria-live="polite" style="display:none;"></div>' +
        '</div>' +
      '</div>';
    document.body.appendChild(overlay);
    overlay.querySelector(".gbs-close").addEventListener("click", close);
    overlay.querySelector("#gbs-add").addEventListener("click", addGrant);
    overlay.querySelector("#gbs-email").addEventListener("input", function () { draftRevision += 1; });
    overlay.querySelector("#gbs-create-link").addEventListener("click", createLink);
    overlay.querySelector("#gbs-email-link").addEventListener("click", emailRestrictedLink);
    overlay.querySelector("#gbs-transfer").addEventListener("click", transfer);
    overlay.addEventListener("click", function (e) { if (e.target === overlay) close(); });
    return overlay;
  }

  function err(msg) {
    var el = document.getElementById("gbs-error");
    if (!el) return;
    el.textContent = msg; el.style.display = msg ? "block" : "none";
  }

  /* #4123 — cancel or switch items: no recipient, role, transfer or pending response survives. */
  function resetShareInputs() {
    draftRevision += 1; err("");
    ["gbs-email", "gbs-email-link-to", "gbs-new-owner"].forEach(function (id) { document.getElementById(id).value = ""; });
    document.getElementById("gbs-role").value = "editor"; document.getElementById("gbs-link-role").value = "viewer";
  }

  function refresh() {
    err("");
    renderSharingWarning();
    var seq = ++refreshSeq, instance = state.instance, resourceType = state.resourceType, resourceId = state.resourceId;
    function current() { return seq === refreshSeq && instance === state.instance && resourceType === state.resourceType && resourceId === state.resourceId; }
    return api("/api/collab/permissions?resource_type=" + encodeURIComponent(resourceType) +
      "&resource_id=" + encodeURIComponent(resourceId))
      .then(function (grants) {
        if (!current()) return;
        var list = document.getElementById("gbs-list");
        list.innerHTML = grants.map(function (g) {
          var isOwner = g.role === "owner";
          return '<div class="gbs-item">' +
            '<span class="gbs-item-name">' + esc(g.grantee_id) + '</span>' +
            '<span class="gbs-item-role">' + esc(roleLabel(g.role)) +
              (isOwner ? esc(T("share-owner-suffix", " · owner")) : "") + '</span>' +
            (isOwner ? "" : '<button class="gbs-item-remove" data-gtype="' + esc(g.grantee_type) +
              '" data-gid="' + esc(g.grantee_id) + '" title="' +
              esc(T("action-remove", "Remove")) + '">×</button>') +
            '</div>';
        }).join("") || '<div class="gbs-hint">' +
          esc(T("share-no-people", "No people added yet.")) + '</div>';
        list.querySelectorAll(".gbs-item-remove").forEach(function (btn) {
          btn.addEventListener("click", function () {
            revoke(btn.getAttribute("data-gtype"), btn.getAttribute("data-gid"));
          });
        });
        return api("/api/collab/links?resource_type=" + encodeURIComponent(resourceType) +
          "&resource_id=" + encodeURIComponent(resourceId));
      })
      .then(function (links) {
        if (!links || !current()) return;
        state.links = Array.isArray(links) ? links : [];
        var list = document.getElementById("gbs-links");
        var linkBase = sharingConfig().linkBase;
        list.innerHTML = links.map(function (l) {
          var viewer = state.resourceType === "slides"
            ? "/suite/slides/shared.html?link="
            : "/suite/docs/shared.html?link=";
          var url = (linkBase || window.location.origin) + viewer + l.token;
          return '<div class="gbs-link">' +
            '<span class="gbs-link-text">' + esc(url) + '</span>' +
            '<span class="gbs-item-role">' + esc(roleLabel(l.role)) + '</span>' +
            '<button class="gbs-btn gbs-ghost" data-copy="' + esc(url) + '">' +
              esc(T("action-copy", "Copy")) + '</button>' +
            '<button class="gbs-item-remove" data-revoke="' + esc(l.token) + '" title="' +
              esc(T("share-revoke", "Revoke")) + '">×</button>' +
            '</div>';
        }).join("") || '<div class="gbs-hint">' +
          esc(T("share-no-links", "No public link yet.")) + '</div>';
        list.querySelectorAll("[data-copy]").forEach(function (btn) {
          btn.addEventListener("click", function () {
            try {
              navigator.clipboard.writeText(btn.getAttribute("data-copy"));
              btn.textContent = T("share-copied", "Copied");
            } catch (_) { window.gbLogError ? gbLogError(_, "refresh") : console.error("refresh", _); }
          });
        });
        list.querySelectorAll("[data-revoke]").forEach(function (btn) {
          btn.addEventListener("click", function () { revokeLink(btn.getAttribute("data-revoke")); });
        });
      })
      .catch(function (e) { if (current()) err(e.message); });
  }

  function grantFailure(res) {
    var note = res && res.notification;
    if (!note) return "";
    if (note.in_app === "failed") {
      return T("share-notify-failed",
        "The grant was saved, but the in-app notification could not be sent.");
    }
    if (note.in_app === "created" && note.email === "failed") {
      return T("share-email-failed",
        "The grant was saved, but the email could not be sent.");
    }
    return "";
  }

  function isCurrent(submitted) {
    return submitted.instance === state.instance && submitted.resourceType === state.resourceType && submitted.resourceId === state.resourceId;
  }

  function addGrant() {
    var input = document.getElementById("gbs-email");
    var email = input.value.trim();
    var role = document.getElementById("gbs-role").value;
    if (!email) { err(T("share-enter-email", "Enter an email")); return; }
    var submitted = { instance: state.instance, revision: draftRevision, email: email,
      resourceType: state.resourceType, resourceId: state.resourceId };
    var key = [submitted.resourceType, submitted.resourceId, email, role].join("|");
    if (pendingGrants[key]) return; // #4131 one outstanding submission per invitation and dialog
    pendingGrants[key] = true; document.getElementById("gbs-add").disabled = true;
    api("/api/collab/permissions", {
      method: "POST",
      body: JSON.stringify({
        resource_type: submitted.resourceType,
        resource_id: submitted.resourceId,
        grantee_type: "user",
        grantee_id: email,
        role: role
      })
    })
      .then(function (res) {
        if (!isCurrent(submitted)) return;
        // The member list updates on its own. Clear the draft only when it is
        // still the one submitted, so a late response for A never erases the
        // recipient B the user is typing in the same field.
        if (draftRevision === submitted.revision && input.value.trim() === submitted.email) {
          input.value = "";
        }
        // refresh() clears the status line; report delivery after it settles
        // so a failed notification is never hidden by a green refresh.
        return refresh().then(function () {
          if (isCurrent(submitted)) err(grantFailure(res));
        });
      })
      .catch(function (e) { if (isCurrent(submitted)) err(e.message); })
      .then(function () { delete pendingGrants[key]; if (isCurrent(submitted)) document.getElementById("gbs-add").disabled = false; });
  }

  function revoke(gtype, gid) {
    api("/api/collab/permissions", {
      method: "DELETE",
      body: JSON.stringify({
        resource_type: state.resourceType,
        resource_id: state.resourceId,
        grantee_type: gtype,
        grantee_id: gid
      })
    })
      .then(refresh)
      .catch(function (e) { err(e.message); });
  }

  function createLink() {
    var cfg = sharingConfig();
    if (!cfg.viable) {
      renderSharingWarning();
      err(T("share-needs-base",
        "Set up P2P or your own domain before creating a shared link."));
      return;
    }
    var role = document.getElementById("gbs-link-role").value;
    api("/api/collab/links", {
      method: "POST",
      body: JSON.stringify({
        resource_type: state.resourceType,
        resource_id: state.resourceId,
        role: role
      })
    })
      .then(refresh)
      .catch(function (e) { err(e.message); });
  }

  function revokeLink(tok) {
    api("/api/collab/links/" + encodeURIComponent(tok), { method: "DELETE" })
      .then(refresh)
      .catch(function (e) { err(e.message); });
  }

  /* #3487 — email a link the owner already created. This never mints a link
   * (so it cannot silently publish a document) and never sends: it hands Mail
   * a recipient, a subject and the restricted URL, and the person presses
   * Send there. Editor links are not offered for email; viewer/commenter keep
   * the document read-only for the recipient. */
  function restrictedLink() {
    var links = Array.isArray(state.links) ? state.links : [];
    return links.filter(function (link) {
      return link && link.token && (link.role === "viewer" || link.role === "commenter");
    })[0] || null;
  }

  function emailRestrictedLink() {
    var input = document.getElementById("gbs-email-link-to");
    var to = input ? input.value.trim() : "";
    if (!to) { err(T("share-enter-email", "Enter an email")); return; }
    var link = restrictedLink();
    if (!link) { err(T("share-no-links", "No public link yet.")); return; }
    if (!window.GBSendEmail || typeof window.GBSendEmail.compose !== "function") {
      err(T("share-no-links", "No public link yet."));
      return;
    }
    var viewer = state.resourceType === "slides"
      ? "/suite/slides/shared.html?link="
      : "/suite/docs/shared.html?link=";
    var base = sharingConfig().linkBase || window.location.origin;
    var url = base + viewer + link.token;
    var label = state.title || T("action-share", "Share");
    var context = T("mail-record-context", "Regarding { $label }", { label: label });
    err("");
    window.GBSendEmail.compose({
      to: to,
      subject: label,
      body: context + "\n\n" + url,
      record: {
        app: state.resourceType,
        entity: "document",
        id: state.resourceId,
        label: label
      }
    });
  }

  function transfer() {
    var email = document.getElementById("gbs-new-owner").value.trim();
    if (!email) { err(T("share-enter-new-owner", "Enter the new owner's email")); return; }
    api("/api/collab/permissions/transfer", {
      method: "POST",
      body: JSON.stringify({
        resource_type: state.resourceType,
        resource_id: state.resourceId,
        new_owner_id: email
      })
    })
      .then(function () {
        document.getElementById("gbs-new-owner").value = "";
        refresh();
      })
      .catch(function (e) { err(e.message); });
  }

  function open(opts) {
    state.instance += 1;
    var ov = build(), key = String(opts.resourceType) + ":" + String(opts.resourceId);
    if (key !== state.key) { state.key = key; resetShareInputs(); }
    state.resourceType = opts.resourceType; state.resourceId = opts.resourceId;
    state.title = opts.title || T("action-share", "Share"); state.links = [];
    ov.querySelector(".gbs-title").textContent = state.title;
    document.getElementById("gbs-list").innerHTML = document.getElementById("gbs-links").innerHTML = "";
    document.getElementById("gbs-add").disabled = false;
    ov.classList.add("gbs-open"); refresh();
  }

  function close() {
    state.instance += 1; refreshSeq += 1;
    if (overlay) { resetShareInputs(); overlay.classList.remove("gbs-open"); }
  }

  function links(resourceType, resourceId) {
    return api(
      "/api/collab/links?resource_type=" + encodeURIComponent(resourceType) +
      "&resource_id=" + encodeURIComponent(resourceId)
    )
      .then(function (list) { return Array.isArray(list) ? list : []; })
      .catch(function () { return []; });
  }

  window.GBCollabShare = { open: open, close: close, links: links };
})(window);
