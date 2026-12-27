"use strict";

function sanitizeHtml(html) {
  var SAFE_TAGS = ["p","h1","h2","h3","h4","h5","h6","ul","ol","li","a",
    "strong","em","b","i","code","pre","blockquote","table","tr","td","th",
    "thead","tbody","img","br","hr","div","span","sup","sub","dl","dt","dd"];
  var SAFE_ATTRS = {
    a: ["href","title","target","rel"],
    img: ["src","alt","width","height"],
    td: ["colspan","rowspan"],
    th: ["colspan","rowspan"],
  };

  html = html.replace(/<script[\s\S]*?<\/script\s*>/gi, "");
  html = html.replace(/<style[\s\S]*?<\/style\s*>/gi, "");
  var dangerousTags = ["iframe","object","embed","form","input","textarea","link","meta","base"];
  dangerousTags.forEach(function (tag) {
    html = html.replace(new RegExp("<\\/?" + tag + "\\b[^>]*>", "gi"), "");
  });

  html = html.replace(/\s+on\w+\s*=\s*(?:"[^"]*"|'[^']*'|[^\s>]+)/gi, "");
  html = html.replace(/(href|src|action)\s*=\s*(?:"javascript:[^"]*"|'javascript:[^']*')/gi, "$1=\"\"");
  html = html.replace(/(href|src|action)\s*=\s*javascript:[^\s>]*/gi, "$1=\"\"");

  html = html.replace(/<\/?([a-zA-Z][a-zA-Z0-9]*)\b[^>]*>/g, function (match, tagName) {
    var lower = tagName.toLowerCase();
    var isClosing = match.charAt(1) === "/";
    if (SAFE_TAGS.indexOf(lower) === -1) return "";
    if (isClosing) return "</" + lower + ">";
    var allowed = SAFE_ATTRS[lower] || [];
    var attrs = "";
    var attrRe = /\s+([a-zA-Z_][\w-]*)\s*=\s*(?:"([^"]*)"|'([^']*)'|(\S+))/g;
    var am;
    while ((am = attrRe.exec(match)) !== null) {
      var attrName = am[1].toLowerCase();
      var attrVal = am[2] !== undefined ? am[2] : (am[3] !== undefined ? am[3] : am[4]);
      if (allowed.indexOf(attrName) === -1) continue;
      if ((attrName === "href" || attrName === "src") && /^\s*javascript\s*:/i.test(attrVal)) continue;
      attrs += " " + attrName + '="' + attrVal.replace(/"/g, "&quot;") + '"';
    }
    if (["br","hr","img"].indexOf(lower) !== -1) return "<" + lower + attrs + " />";
    return "<" + lower + attrs + ">";
  });

  return html;
}


function shareFile(path) {
    var fileName = path.split("/").pop() || "file";
    var modal = document.getElementById("share-modal");
    if (modal) modal.remove();
    modal = document.createElement("div");
    modal.id = "share-modal";
    modal.style.cssText = "position: fixed; top: 0; left: 0; width: 100%; height: 100%; background: color-mix(in srgb, var(--id-paper) 85%, transparent); display: flex; align-items: center; justify-content: center; z-index: var(--z-system); backdrop-filter: blur(8px);";
    const container = document.createElement("div");
    container.style.cssText = "background: var(--id-surface-solid); border:1px solid var(--id-line); border-radius: var(--id-radius-control); width: 90%; max-width: 560px; padding: 24px; box-shadow: 0 25px 50px -12px color-mix(in srgb, var(--id-overlay) 50%, transparent);";
    var titleText = driveT("drive-share-modal-title", 'Share "{name}"', { name: fileName });
    var expiresLabel = driveT("drive-share-expires", "Link expires");
    var expiry1 = driveT("drive-share-expiry-1", "In 1 day");
    var expiry7 = driveT("drive-share-expiry-7", "In 7 days");
    var expiry30 = driveT("drive-share-expiry-30", "In 30 days");
    var expiryNever = driveT("drive-share-expiry-never", "Never (not recommended)");
    var createLabel = driveT("drive-create-link", "Create link");
    var copyLabel = driveT("drive-copy", "Copy");
    var revokeLabel = driveT("drive-revoke", "Revoke");
    var personTitle = driveT("drive-share-with-person", "Share with a person");
    var recipientPlaceholder = driveT("drive-share-recipient-placeholder", "Email or username");
    var canView = driveT("drive-can-view", "Can view");
    var canEdit = driveT("drive-can-edit", "Can edit");
    var recipientHint = driveT("drive-type-at-least-two-characters-to-find-an-account", "Type at least two characters to find an account.");
    var emailTitle = driveT("drive-share-send-email-heading", "Send the link by email");
    var loadingLabel = driveT("label-loading", "Loading...");
    var emailToPlaceholder = driveT("drive-share-email-to-placeholder", "name@example.com, other@example.com");
    var optionalMessage = driveT("drive-share-optional-message", "Optional message");
    var sendLabel = driveT("drive-share-send-link", "Send link");
    var closeLabel = driveT("action-close", "Close");
    var expiring = function (key, label) { return '<option value="' + key + '"' + (key === "7" ? " selected" : "") + '>' + escapeHtml(label) + '</option>'; };
    container.innerHTML =
        '<div style="display:flex; justify-content:space-between; align-items:center; margin-bottom:16px;">' +
        '<h3 style="margin:0; color:var(--id-muted); font-size:1.25rem;">' + escapeHtml(titleText) + '</h3>' +
        '<button onclick="document.getElementById(\'share-modal\').remove()" style="background:none; border:none; color:var(--id-muted); font-size: var(--id-text-3xl); cursor:pointer;">\u00D7</button></div>' +
        '<div style="display:flex; gap:10px; align-items:center; margin-bottom:12px;">' +
        '<label for="share-expiry" style="color:var(--id-muted); font-size: var(--id-text-xs);">' + escapeHtml(expiresLabel) + '</label>' +
        '<select id="share-expiry" style="background:var(--id-paper); border:1px solid var(--id-line); border-radius: var(--id-radius-sm); color:var(--id-muted); padding:8px 10px; font-size: var(--id-text-xs);">' +
        expiring("7", expiry7) + expiring("1", expiry1) + expiring("30", expiry30) + expiring("never", expiryNever) +
        '</select>' +
        '<button id="share-create-btn" onclick="DriveModule.createShareLinkNow(\'' + escapeJs(path) + '\')" style="margin-left:auto; background:var(--id-accent); border:none; border-radius: var(--id-radius-sm); color:var(--id-surface-solid); padding:8px 16px; cursor:pointer; font-weight:500; font-size: var(--id-text-xs);">' + escapeHtml(createLabel) + '</button>' +
        '</div>' +
        '<p id="share-status" role="status" aria-live="polite" style="color:var(--id-muted); font-size: var(--id-text-xs); margin:0 0 12px;"></p>' +
        '<div id="share-link-row" style="display:none; gap:8px; margin-bottom:16px;">' +
        '<input type="text" id="share-link-input" readonly value="" style="flex-grow:1; background:var(--id-paper); border:1px solid var(--id-line); border-radius: var(--id-radius-sm); color:var(--id-muted); padding:10px 14px; font-size: var(--id-text-xs);" />' +
        '<button onclick="DriveModule.copyShareLink()" style="background:var(--id-accent); border:none; border-radius: var(--id-radius-sm); color:var(--id-surface-solid); padding:0 16px; cursor:pointer; font-weight:500; font-size: var(--id-text-xs);">' + escapeHtml(copyLabel) + '</button>' +
        '<button onclick="DriveModule.revokeShareLinkFromModal(\'' + escapeJs(path) + '\')" style="background:var(--id-danger); border:none; border-radius: var(--id-radius-sm); color:var(--id-surface-solid); padding:0 16px; cursor:pointer; font-weight:500; font-size: var(--id-text-xs);">' + escapeHtml(revokeLabel) + '</button>' +
        '</div>' +
        '<div id="share-person-section" style="border-top:1px solid var(--id-line); padding-top:14px;">' +
        '<h4 style="margin:0 0 8px; color:var(--id-muted); font-size: var(--id-text-sm);">' + escapeHtml(personTitle) + '</h4>' +
        '<div style="display:flex; gap:8px;">' +
        '<input id="share-recipient-input" type="search" placeholder="' + escapeHtml(recipientPlaceholder) + '" autocomplete="off" style="flex-grow:1; background:var(--id-paper); border:1px solid var(--id-line); border-radius: var(--id-radius-sm); color:var(--id-muted); padding:9px 12px; font-size: var(--id-text-xs);" />' +
        '<select id="share-role" style="background:var(--id-paper); border:1px solid var(--id-line); border-radius: var(--id-radius-sm); color:var(--id-muted); padding:9px 10px; font-size: var(--id-text-xs);">' +
        '<option value="read">' + escapeHtml(canView) + '</option>' +
        '<option value="write">' + escapeHtml(canEdit) + '</option>' +
        '</select>' +
        '</div>' +
        '<div id="share-recipient-results" style="margin-top:8px;"></div>' +
        '<p id="share-recipient-status" style="color:var(--id-muted); font-size: var(--id-text-xs); margin:8px 0 0;">' + escapeHtml(recipientHint) + '</p>' +
        '</div>' +
        '<div style="border-top:1px solid var(--id-line); padding-top:14px; margin-top:14px;">' +
        '<h4 style="margin:0 0 8px; color:var(--id-muted); font-size: var(--id-text-sm);">' + escapeHtml(emailTitle) + '</h4>' +
        '<div style="display:flex; gap:8px; margin-bottom:8px;">' +
        '<select id="share-email-sender" style="background:var(--id-paper); border:1px solid var(--id-line); border-radius: var(--id-radius-sm); color:var(--id-muted); padding:9px 10px; font-size: var(--id-text-xs); max-width:220px;">' +
        '<option value="">' + escapeHtml(loadingLabel) + '</option>' +
        '</select>' +
        '<input id="share-email-to" type="text" placeholder="' + escapeHtml(emailToPlaceholder) + '" autocomplete="off" style="flex-grow:1; background:var(--id-paper); border:1px solid var(--id-line); border-radius: var(--id-radius-sm); color:var(--id-muted); padding:9px 12px; font-size: var(--id-text-xs);" />' +
        '</div>' +
        '<textarea id="share-email-message" rows="2" placeholder="' + escapeHtml(optionalMessage) + '" style="width:100%; box-sizing:border-box; background:var(--id-paper); border:1px solid var(--id-line); border-radius: var(--id-radius-sm); color:var(--id-muted); padding:9px 12px; font-size: var(--id-text-xs); resize:vertical;"></textarea>' +
        '<div style="display:flex; align-items:center; gap:10px; margin-top:8px;">' +
        '<button id="share-email-send" onclick="DriveModule.sendShareEmail(\'' + escapeJs(path) + '\')" style="background:var(--id-accent); border:none; border-radius: var(--id-radius-sm); color:var(--id-surface-solid); padding:9px 16px; cursor:pointer; font-weight:500; font-size: var(--id-text-xs);">' + escapeHtml(sendLabel) + '</button>' +
        '<span id="share-email-status" role="status" aria-live="polite" style="color:var(--id-muted); font-size: var(--id-text-xs);"></span>' +
        '</div>' +
        '</div>' +
        '<div style="display:flex; justify-content:flex-end; margin-top:16px;">' +
        '<button onclick="document.getElementById(\'share-modal\').remove()" style="background:var(--id-fill); border:none; border-radius: var(--id-radius-sm); color:var(--id-muted); padding:10px 20px; cursor:pointer; font-weight:500; font-size: var(--id-text-xs);">' + escapeHtml(closeLabel) + '</button>' +
        '</div>';
    modal.appendChild(container);
    document.body.appendChild(modal);

    var product = window.productConfig || {};
    var desktopLocal = product.shell_mode === true ||
        product.desktop_local === true ||
        product.is_desktop === true ||
        product.no_security === true;
    if (desktopLocal) {
        var personSection = document.getElementById("share-person-section");
        if (personSection) personSection.style.display = "none";
    }

    bindShareRecipientSearch(path);
    loadExistingShareLink(path);
    loadShareEmailSenders();
}

function shareExpiryIso() {
    var select = document.getElementById("share-expiry");
    var value = select ? select.value : "7";
    if (value === "never") return null;
    var days = parseInt(value, 10);
    if (!isFinite(days) || days <= 0) return null;
    return new Date(Date.now() + days * 24 * 60 * 60 * 1000).toISOString();
}

async function loadExistingShareLink(path) {
    var status = document.getElementById("share-status");
    try {
        var existing = await apiRequest("/share-links?path=" + encodeURIComponent(path) + "&bucket=" + encodeURIComponent(getEffectiveBucket()) + "&scope=" + currentScope);
        var live = (existing || []).find(function (l) { return !l.revoked && !isExpired(l.expires_at); });
        if (!live) {
            if (status) status.textContent = gbT("drive-no-live-link-yet-choose-an-expiry-and-create-one", "No live link yet. Choose an expiry and create one.");
            return;
        }
        showShareLink(live);
    } catch (e) {
        if (status) status.textContent = gbT("drive-choose-an-expiry-and-create-a-link", "Choose an expiry and create a link.");
    }
}

function isExpired(value) {
    if (!value) return false;
    var when = Date.parse(value);
    return isFinite(when) && when <= Date.now();
}

function shareLinkReach(url) {
    try {
        var host = new URL(url, window.location.href).hostname.toLowerCase();
        if (host === "localhost" || host === "127.0.0.1" || host === "::1" ||
            host === "[::1]" || host.endsWith(".localhost")) {
            return driveT("drive-share-reach-local", "Only this machine can open this link.");
        }
        return driveT("drive-share-reach-host", "Anyone who can reach {host} can open this link.", { host: host });
    } catch (e) {
        return "";
    }
}

function showShareLink(result) {
    var status = document.getElementById("share-status");
    var row = document.getElementById("share-link-row");
    var input = document.getElementById("share-link-input");
    if (!row || !input) return;
    var rawUrl = String(result.url || "");
    input.value = /^https?:\/\//i.test(rawUrl) ? rawUrl : window.location.origin + rawUrl;
    var reach = shareLinkReach(input.value);
    row.style.display = "flex";
    row.dataset.token = result.token || "";
    if (status) {
        if (!result.expires_at) {
            status.textContent = gbT("drive-str-anyone-with-this-link-can-download-the-file-un", "Anyone with this link can download the file until it is revoked (no expiry). ") + reach;
        } else if (isExpired(result.expires_at)) {
            status.textContent = gbT("drive-str-this-link-expired-on", "This link expired on ") + gbFormatDateTime(new Date(result.expires_at)) + ".";
        } else {
            status.textContent = gbT("drive-str-anyone-with-this-link-can-download-the-file-un", "Anyone with this link can download the file until ") +
                gbFormatDateTime(new Date(result.expires_at)) + ". Revoke it at any time. " + reach;
        }
    }
    var createBtn = document.getElementById("share-create-btn");
    if (createBtn) createBtn.style.display = "none";
}

async function createShareLinkNow(path) {
    var status = document.getElementById("share-status");
    if (status) status.textContent = gbT("drive-creating-secure-link", "Creating secure link...");
    try {
        var payload = { bucket: getEffectiveBucket(), path: path, scope: currentScope };
        var expires = shareExpiryIso();
        if (expires) payload.expires_at = expires;
        var result = await apiRequest("/share-link", {
            method: "POST",
            body: JSON.stringify(payload),
        });
        showShareLink(result);
    } catch (err) {
        if (status) status.textContent = gbT("drive-str-failed-to-create-link", "Failed to create link: ") + err.message;
    }
}

function bindShareRecipientSearch(path) {
    var input = document.getElementById("share-recipient-input");
    var results = document.getElementById("share-recipient-results");
    var status = document.getElementById("share-recipient-status");
    if (!input || !results) return;
    var timer;
    input.addEventListener("input", function () {
        clearTimeout(timer);
        var query = input.value.trim();
        results.innerHTML = "";
        if (query.length < 2) {
            if (status) status.textContent = gbT("drive-type-at-least-two-characters-to-find-an-account", "Type at least two characters to find an account.");
            return;
        }
        timer = setTimeout(async function () {
            try {
                var people = await apiRequest("/share/recipients?query=" + encodeURIComponent(query));
                if (!people || !people.length) {
                    if (status) status.textContent = gbT("drive-no-account-matches-that-email-or-username", "No account matches that email or username.");
                    return;
                }
                if (status) status.textContent = gbT("drive-choose-an-account-to-share-with", "Choose an account to share with:");
                results.innerHTML = people.map(function (person) {
                    return '<button type="button" class="btn-primary" data-recipient="' + escapeHtml(person.id) +
                        '" data-email="' + escapeHtml(person.email) +
                        '" style="display:block; width:100%; text-align:left; margin:4px 0; padding:8px 10px; background:var(--id-paper); border:1px solid var(--id-line); border-radius: var(--id-radius-sm); color:var(--id-muted); cursor:pointer; font-size: var(--id-text-xs);">' +
                        escapeHtml(person.email) + ' <span style="color:var(--id-muted);">' + escapeHtml(person.username || "") + '</span></button>';
                }).join("");
                Array.prototype.forEach.call(results.querySelectorAll("[data-recipient]"), function (btn) {
                    btn.addEventListener("click", function () {
                        shareWithRecipient(path, btn.getAttribute("data-recipient"), btn.getAttribute("data-email"));
                    });
                });
            } catch (err) {
                if (status) status.textContent = gbT("drive-str-could-not-search-accounts", "Could not search accounts: ") + err.message;
            }
        }, 300);
    });
}

async function shareWithRecipient(path, recipientId, email) {
    var role = document.getElementById("share-role");
    var status = document.getElementById("share-recipient-status");
    try {
        await apiRequest("/share", {
            method: "POST",
            body: JSON.stringify({
                bucket: getEffectiveBucket(),
                path: path,
                recipient_id: recipientId || email,
                permissions: role ? role.value : "read",
                scope: currentScope,
            }),
        });
        if (status) status.textContent = driveT("drive-str-shared-with", "Shared with") + " " + (email || "the selected account") + ". It now appears in their Shared tab.";
        showNotification(driveT("drive-str-shared-with", "Shared with") + " " + (email || "the selected account"), "success");
    } catch (err) {
        if (status) status.textContent = driveT("drive-str-share-failed", "Share failed:") + " " + humanizeError(err.message);
    }
}

async function loadShareEmailSenders() {
    var select = document.getElementById("share-email-sender");
    var status = document.getElementById("share-email-status");
    if (!select) return;
    try {
        var payload = await apiRequest("/share/email/accounts");
        var options = [];
        if (payload && payload.native && payload.native.configured) {
            options.push('<option value="">Server email' +
                (payload.native.from ? " (" + escapeHtml(payload.native.from) + ")" : "") +
                "</option>");
        }
        (payload && payload.accounts ? payload.accounts : []).forEach(function (account) {
            var label = account.email || account.display_name || "Connected account";
            options.push('<option value="' + escapeHtml(account.id) + '">' + escapeHtml(label) + "</option>");
        });
        var sendBtn = document.getElementById("share-email-send");
        var toInput = document.getElementById("share-email-to");
        if (!options.length) {
            select.innerHTML = '<option value="" data-i18n="drive-state-no-email-sender-configured"></option>';
            select.disabled = true;
            if (sendBtn) sendBtn.disabled = true;
            if (toInput) toInput.disabled = true;
            if (status) status.textContent = gbT("drive-connect-gmail-outlook-in-integrations-or-configu", "Connect Gmail/Outlook in Integrations or configure the server mailbox.");
        } else {
            select.disabled = false;
            if (sendBtn) sendBtn.disabled = false;
            if (toInput) toInput.disabled = false;
            select.innerHTML = options.join("");
        }
    } catch (error) {
        select.innerHTML = '<option value="" data-i18n="drive-state-sender-lookup-failed"></option>';
        select.disabled = true;
        if (status) status.textContent = error.message || "Could not load email senders.";
    }
}

