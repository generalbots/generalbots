"use strict";

/* #3483 — server transport for the composer's drafts, split out of
 * 02b_drafts.js to keep both files small.
 *
 * `POST /api/email/draft/auto` is the upsert: with `draft_id` it updates the
 * caller's row, without it inserts. A row deleted elsewhere answers 404 (or a
 * real 409): the text is then written as a copy instead of being lost. The
 * local snapshot stays in 02b_drafts.js; this module only talks to the API. */

(function () {
    function draftHeaders() {
        var headers = { "Content-Type": "application/json" };
        if (typeof window.mailAuthHeaders === "function" && typeof window.mailSuiteToken === "function") {
            Object.assign(headers, window.mailAuthHeaders(window.mailSuiteToken()));
        }
        return headers;
    }

    function deleteServer(draftId) {
        if (!draftId) return Promise.resolve(true);
        var request = window.mailFetch || window.fetch;
        return request("/api/email/draft/" + encodeURIComponent(draftId), {
            method: "DELETE",
            headers: draftHeaders(),
            credentials: "same-origin"
        }).then(function (response) {
            // A draft already gone is the desired end state.
            return response.ok || response.status === 404;
        }).catch(function (error) {
            console.debug("[gb-mail] draft delete failed", error);
            return false;
        });
    }

    function newClientKey() {
        try {
            if (window.crypto && typeof window.crypto.randomUUID === "function") {
                return "cdk-" + window.crypto.randomUUID();
            }
        } catch (error) { /* fall through */ }
        return "cdk-" + Date.now().toString(36) + "-" +
            Math.random().toString(36).slice(2, 12) + Math.random().toString(36).slice(2, 8);
    }

    function clientDraftKey(data) {
        var key = (data && data.clientDraftKey) || "";
        if (!key) {
            var form = document.getElementById("compose-form");
            key = form && typeof form.getAttribute === "function"
                ? form.getAttribute("data-client-draft-key") || "" : "";
        }
        if (!key) {
            key = newClientKey();
            var current = document.getElementById("compose-form");
            if (current && typeof current.setAttribute === "function") {
                current.setAttribute("data-client-draft-key", key);
            }
        }
        return key;
    }

    function saveServer(data) {
        var headers = draftHeaders();
        var payload = {
            account_id: data.accountId,
            to: data.to,
            cc: data.cc || undefined,
            bcc: data.bcc || undefined,
            subject: data.subject,
            body_html: data.body,
            client_draft_key: clientDraftKey(data),
            attachments: (data.attachments || []).map(function (item) {
                return { name: item.name, type: item.type, size: item.size };
            })
        };
        if (data.draftId) payload.draft_id = data.draftId;
        var SAVE_TIMEOUT_MS = 12000;
        function post(body) {
            var controller = null;
            try { if (typeof AbortController === "function") controller = new AbortController(); } catch (e) {}
            var timer = null;
            if (controller && typeof setTimeout === "function") {
                timer = setTimeout(function () { try { controller.abort(); } catch (e) {} }, SAVE_TIMEOUT_MS);
            }
            var options = {
                method: "POST",
                headers: headers,
                credentials: "same-origin",
                body: JSON.stringify(body)
            };
            if (controller) options.signal = controller.signal;
            return fetch("/api/email/draft/auto", options).then(function (response) {
                if (timer) clearTimeout(timer);
                return response;
            }, function (error) {
                if (timer) clearTimeout(timer);
                throw { status: 0, timeout: !!(error && error.name === "AbortError") };
            });
        }
        function sendWithRetry(body, retriesLeft) {
            // #3680 — a timeout/network retry reuses the exact same payload
            // including client_draft_key, so the server upserts one draft row.
            return post(body).catch(function (error) {
                if (retriesLeft > 0 && error && error.status === 0) {
                    return sendWithRetry(body, retriesLeft - 1);
                }
                throw error;
            });
        }
        return sendWithRetry(payload, 1).then(function (response) {
            if (response.status === 404 || response.status === 409) {
                var copy = Object.assign({}, payload);
                delete copy.draft_id;
                return sendWithRetry(copy, 1).then(function (retry) {
                    if (!retry.ok) throw { status: retry.status, conflict: true };
                    return retry.json().then(function (row) {
                        return { row: row, copied: true };
                    });
                });
            }
            if (!response.ok) throw { status: response.status };
            return response.json().then(function (row) { return { row: row, copied: false }; });
        }).then(function (result) {
            var row = result.row || {};
            var id = row.id || row.draft_id;
            var form = document.getElementById("compose-form");
            if (id && form) form.setAttribute("data-draft-id", id);
            if (form && row.client_draft_key &&
                typeof form.setAttribute === "function") {
                form.setAttribute("data-client-draft-key", row.client_draft_key);
            }
            return result;
        });
    }

    window.GBMailDraftsServer = {
        headers: draftHeaders,
        remove: deleteServer,
        save: saveServer
    };
})();
