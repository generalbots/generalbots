/* Meet — governance and compliance panel (#3152).
 *
 * Retention/legal hold, purge, compliance export, moderation reports, slow
 * mode/attachment/link policy and bot/app members. Every button calls a route
 * that enforces the same rule server-side; the panel only hides dead actions.
 */
(function () {
    "use strict";

    var MM = window.GBMeetMessaging;
    if (!MM) return;

    function t(key, fallback) {
        return MM.t(key, fallback);
    }

    function room() {
        return MM.roomById(MM.state.roomId);
    }

    function canManage() {
        var role = MM.myRole ? MM.myRole(room()) : "";
        return role === "owner" || role === "moderator";
    }

    function isOwner() {
        return MM.myRole ? MM.myRole(room()) === "owner" : false;
    }

    function api(path, options) {
        return MM.api("/" + MM.state.roomId + path, options);
    }

    function status(text) {
        var node = document.getElementById("mm-governance-status");
        if (node) node.textContent = text || "";
    }

    function el(tag, cls, text) {
        var node = document.createElement(tag);
        if (cls) node.className = cls;
        if (text != null) node.textContent = text;
        return node;
    }

    function shell() {
        var html = '<div id="mm-governance-section" class="mm-settings-section">' +
            '<strong class="mm-panel-title">' + MM.escape(t("meet-msg-governance", "Governance")) +
            "</strong>";
        if (!canManage()) {
            return html + '<p class="mm-hint">' +
                MM.escape(t("meet-msg-governance-readonly",
                    "Only the owner or a moderator can manage governance.")) + "</p></div>";
        }
        html +=
            '<form id="mm-governance-form" class="mm-settings-form">' +
            '<label class="mm-settings-label">' + MM.escape(t("meet-msg-slow-mode", "Slow mode (seconds)")) +
            '<input type="number" id="mm-gov-slow" min="0" value="0" /></label>' +
            '<label class="mm-settings-label"><input type="checkbox" id="mm-gov-block-attach" /> ' +
            MM.escape(t("meet-msg-block-attachments", "Block attachments")) + "</label>" +
            '<label class="mm-settings-label"><input type="checkbox" id="mm-gov-block-links" /> ' +
            MM.escape(t("meet-msg-block-links", "Block links")) + "</label>" +
            '<label class="mm-settings-label">' + MM.escape(t("meet-msg-guest-domains", "Guest e-mail domains (comma separated)")) +
            '<input type="text" id="mm-gov-domains" placeholder="acme.com, partner.org" /></label>' +
            '<label class="mm-settings-label"><input type="checkbox" id="mm-gov-guests" checked /> ' +
            MM.escape(t("meet-msg-guests-allowed", "Guests allowed")) + "</label>" +
            '<label class="mm-settings-label">' + MM.escape(t("meet-msg-guest-expiry", "Guest access expiry")) +
            '<input type="datetime-local" id="mm-gov-guest-expiry" /></label>' +
            '<label class="mm-settings-label">' + MM.escape(t("meet-msg-retention", "Retention (days)")) +
            '<input type="number" id="mm-gov-retention" min="0" /></label>' +
            '<label class="mm-settings-label"><input type="checkbox" id="mm-gov-hold" /> ' +
            MM.escape(t("meet-msg-legal-hold", "Legal hold (blocks deletion/purge)")) + "</label>" +
            '<button type="submit" class="mm-btn">' + MM.escape(t("meet-msg-save", "Save policy")) + "</button>" +
            "</form>" +
            '<p class="mm-settings-status" id="mm-governance-status" role="status" aria-live="polite"></p>' +
            '<div class="mm-settings-actions">' +
            '<button type="button" class="mm-btn-link" id="mm-gov-purge">' +
            MM.escape(t("meet-msg-purge", "Purge expired messages")) + "</button>" +
            '<button type="button" class="mm-btn-link" id="mm-gov-export">' +
            MM.escape(t("meet-msg-export", "Export room (JSON)")) + "</button>" +
            "</div>" +
            '<strong class="mm-panel-title">' + MM.escape(t("meet-msg-reports", "Moderation reports")) +
            '</strong><button type="button" class="mm-btn-link" id="mm-gov-reports-load">' +
            MM.escape(t("meet-msg-refresh", "Refresh")) + "</button>" +
            '<ul class="mm-member-list" id="mm-gov-reports"></ul>' +
            '<strong class="mm-panel-title">' + MM.escape(t("meet-msg-bots", "Bot / app members")) +
            "</strong>" +
            '<div class="mm-settings-form">' +
            '<label class="mm-settings-label">' + MM.escape(t("meet-msg-bot-name", "Bot name")) +
            '<input type="text" id="mm-gov-bot-name" maxlength="120" /></label>' +
            '<label class="mm-settings-label">' + MM.escape(t("meet-msg-bot-kind", "Kind")) +
            '<select id="mm-gov-bot-kind"><option value="bot">BOT</option>' +
            '<option value="app">APP</option></select></label>' +
            '<button type="button" class="mm-btn" id="mm-gov-bot-create">' +
            MM.escape(t("meet-msg-create", "Create")) + "</button></div>" +
            '<div id="mm-gov-bot-result"></div>' +
            "</div>";
        return html;
    }

    function fill() {
        var hold = document.getElementById("mm-gov-hold");
        var guests = document.getElementById("mm-gov-guests");
        if (hold) hold.checked = false;
        if (guests) guests.checked = true;
        api("/policy")
            .then(function (policy) {
                if (!policy) return;
                if (hold) hold.checked = !!policy.legal_hold;
                if (guests) guests.checked = policy.guests_allowed !== false;
                var slow = document.getElementById("mm-gov-slow");
                if (slow) slow.value = policy.slow_mode_seconds || 0;
                var ret = document.getElementById("mm-gov-retention");
                if (ret) ret.value = policy.retention_days == null ? "" : policy.retention_days;
                var domains = document.getElementById("mm-gov-domains");
                if (domains) domains.value = (policy.guest_domains || []).join(", ");
                var blockA = document.getElementById("mm-gov-block-attach");
                if (blockA) blockA.checked = !!policy.block_attachments;
                var blockL = document.getElementById("mm-gov-block-links");
                if (blockL) blockL.checked = !!policy.block_links;
            })
            .catch(function (error) { status(MM.errorText(error)); });
    }

    function bind() {
        var form = document.getElementById("mm-governance-form");
        if (form && form.dataset.bound !== "1") {
            form.dataset.bound = "1";
            form.addEventListener("submit", function (event) {
                event.preventDefault();
                var domains = (document.getElementById("mm-gov-domains") || {}).value || "";
                var expiry = (document.getElementById("mm-gov-guest-expiry") || {}).value || "";
                var retention = (document.getElementById("mm-gov-retention") || {}).value || "";
                var body = {
                    slow_mode_seconds: parseInt((document.getElementById("mm-gov-slow") || {}).value || "0", 10),
                    block_attachments: !!(document.getElementById("mm-gov-block-attach") || {}).checked,
                    block_links: !!(document.getElementById("mm-gov-block-links") || {}).checked,
                    guests_allowed: !!(document.getElementById("mm-gov-guests") || {}).checked,
                    guest_domains: domains.split(",").map(function (d) { return d.trim(); }).filter(Boolean),
                    legal_hold: !!(document.getElementById("mm-gov-hold") || {}).checked
                };
                if (retention !== "") body.retention_days = parseInt(retention, 10);
                if (expiry) body.guest_access_expires_at = new Date(expiry).toISOString();
                api("/policy", { method: "POST", body: JSON.stringify(body) })
                    .then(function () { status(t("meet-msg-settings-saved", "Settings saved")); })
                    .catch(function (error) { status(MM.errorText(error)); });
            });
        }
        var purge = document.getElementById("mm-gov-purge");
        if (purge && purge.dataset.bound !== "1") {
            purge.dataset.bound = "1";
            purge.addEventListener("click", function () {
                if (purge.dataset.armed !== "1") {
                    purge.dataset.armed = "1";
                    purge.textContent = t("meet-msg-purge-confirm", "Click again to purge");
                    return;
                }
                purge.dataset.armed = "";
                api("/purge", { method: "POST", body: JSON.stringify({}) })
                    .then(function (result) {
                        status(t("meet-msg-purged", "Purged") + " " +
                            ((result && result.affected) || 0) + " " +
                            t("meet-msg-messages", "messages"));
                    })
                    .catch(function (error) { status(MM.errorText(error)); });
            });
        }
        var exportBtn = document.getElementById("mm-gov-export");
        if (exportBtn && exportBtn.dataset.bound !== "1") {
            exportBtn.dataset.bound = "1";
            exportBtn.addEventListener("click", function () {
                var active = MM.composerKey();
                var roomId = MM.state.roomId;
                if (!roomId) return;
                MM.request(MM.base + "/" + encodeURIComponent(roomId) + "/export")
                    .then(function (response) {
                        if (!response.ok) throw new Error("export failed");
                        return response.blob();
                    })
                    .then(function (blob) {
                        if (active !== MM.composerKey() || !exportBtn.isConnected) return;
                        var url = URL.createObjectURL(blob);
                        try {
                            var link = document.createElement("a");
                            link.href = url;
                            link.download = "meet-room-" + roomId + ".json";
                            link.click();
                            status(t("meet-msg-exported", "Export prepared and audited"));
                        } finally {
                            setTimeout(function () { URL.revokeObjectURL(url); }, 1000);
                        }
                    })
                    .catch(function (error) {
                        if (active === MM.composerKey()) status(MM.errorText(error));
                    });
            });
        }
        var loadReports = document.getElementById("mm-gov-reports-load");
        if (loadReports && loadReports.dataset.bound !== "1") {
            loadReports.dataset.bound = "1";
            loadReports.addEventListener("click", loadReportRows);
        }
        var botCreate = document.getElementById("mm-gov-bot-create");
        if (botCreate && botCreate.dataset.bound !== "1") {
            botCreate.dataset.bound = "1";
            botCreate.addEventListener("click", function () {
                var name = ((document.getElementById("mm-gov-bot-name") || {}).value || "").trim();
                var kind = ((document.getElementById("mm-gov-bot-kind") || {}).value || "bot");
                if (!name) return;
                api("/bots", { method: "POST", body: JSON.stringify({ name: name, kind: kind }) })
                    .then(function (result) {
                        var box = document.getElementById("mm-gov-bot-result");
                        if (!box) return;
                        box.innerHTML = "";
                        box.appendChild(el("p", "mm-hint",
                            t("meet-msg-bot-token", "Bot token (shown once)") + ": " + (result.badge || "BOT")));
                        var input = document.createElement("input");
                        input.type = "text";
                        input.readOnly = true;
                        input.value = result.token;
                        box.appendChild(input);
                        return MM.loadMembers();
                    })
                    .catch(function (error) { status(MM.errorText(error)); });
            });
        }
        loadReportRows();
    }

    function loadReportRows() {
        var list = document.getElementById("mm-gov-reports");
        if (!list) return;
        api("/reports")
            .then(function (reports) {
                list.innerHTML = "";
                if (!reports || !reports.length) {
                    list.appendChild(el("li", "mm-empty", t("meet-msg-no-reports", "No reports")));
                    return;
                }
                reports.forEach(function (report) {
                    var item = el("li", "mm-member-row");
                    var main = el("div", "mm-member-main");
                    main.appendChild(el("span", "mm-member-name", report.reason));
                    main.appendChild(el("span", "mm-member-joined",
                        report.status + " \u00B7 " + report.created_at));
                    item.appendChild(main);
                    list.appendChild(item);
                });
            })
            .catch(function (error) {
                list.innerHTML = "";
                list.appendChild(el("li", "mm-empty", MM.errorText(error)));
            });
    }

    var baseOpenSettings = MM.openSettings;
    MM.openSettings = function () {
        var result = baseOpenSettings.apply(MM, arguments);
        var panel = document.getElementById("mm-settings-panel");
        if (!panel || panel.hidden || !MM.state.roomId) return result;
        var old = document.getElementById("mm-governance-section");
        if (old) old.remove();
        panel.insertAdjacentHTML("beforeend", shell());
        fill();
        bind();
        return result;
    };

    MM.moderateMember = function (userId, action, seconds, reason) {
        return api("/moderate/" + encodeURIComponent(userId), {
            method: "POST",
            body: JSON.stringify({ action: action, seconds: seconds || 3600, reason: reason || "moderation" })
        });
    };
})();
