"use strict";

/* #3289 — credential connect flow for the in-chat provider card.
 * Split out of 72_surface_forms.js so that file stays under the 450-line
 * ceiling; the card renderer calls this module through window.GBConnectFlow. */
(function () {
    "use strict";

    var CONNECT_ERRORS = {
        400: ["chat-connect-invalid", "The values were rejected. Review the fields and try again."],
        401: ["chat-connect-expired", "Your session expired. Sign in again and retry."],
        403: ["chat-connect-forbidden", "This workspace does not allow you to connect this provider."],
        409: ["chat-connect-exists", "This provider is already connected."],
        422: ["chat-connect-invalid", "The values were rejected. Review the fields and try again."],
        503: ["chat-connect-vault", "The credential vault is unavailable. Nothing was stored; try again shortly."],
    };

    /* The catalogue's `auth.fields`, exactly as the Integrations app reads
     * them — one entry per credential the provider declares. */
    function connectProfile(data, slug) {
        var provider = data && typeof data === "object" ? data : {};
        var auth = provider.auth && typeof provider.auth === "object" ? provider.auth : {};
        var fields = (Array.isArray(auth.fields) ? auth.fields : []).map(function (raw) {
            if (!raw || typeof raw !== "object" || !raw.key) return null;
            var kind = String(raw.input_type || "").toLowerCase();
            var secret = raw.secret === true || kind === "password";
            return {
                id: String(raw.key),
                label: String(raw.label || raw.key),
                type: secret ? "password" : kind === "number" ? "number" : "text",
                required: raw.required !== false,
                placeholder: String(raw.placeholder || ""),
                secret: secret,
            };
        }).filter(Boolean);
        return {
            id: String(provider.id || slug),
            name: String(provider.name || provider.id || slug),
            method: String(auth.method || "").toLowerCase(),
            leastPrivilege: typeof auth.least_privilege === "string" ? auth.least_privilege : "",
            fields: fields,
        };
    }

    function connectText(key, fallback, params) {
        var text = typeof gbT === "function" ? gbT(key, fallback, params) : fallback;
        if (params && typeof params === "object") {
            Object.keys(params).forEach(function (name) {
                text = String(text).replace(new RegExp("\\{\\s*\\$?" + name + "\\s*\\}", "g"), String(params[name]));
            });
        }
        return text;
    }

    /* The live region ships hidden so an idle card stays tight; reveal it
     * before writing, so the announcement carries the new text. */
    function connectSay(card, text, tone) {
        var node = card.querySelector("[data-gb-connect-status]");
        if (!node) return;
        node.hidden = !text;
        node.textContent = text || "";
        node.className = !text ? "surface-help" : tone === "ok"
            ? "surface-callout tone-success" : tone === "warn" ? "surface-callout tone-error" : "surface-callout";
    }

    function connectPendingState(patch) {
        var api = window.gbConnectPending;
        if (!api) return null;
        try {
            if (patch === null) { if (api.clear) api.clear(); return null; }
            if (patch && api.patch) api.patch(patch);
            return api.read ? api.read() : null;
        } catch (error) {
            return null;
        }
    }

    function connectRequest(path, init) {
        if (typeof window.connectApi === "function") return window.connectApi(path, init);
        return Promise.reject(new Error("connect api unavailable"));
    }

    /* POST .../test is the verify step; the GET reads the row's
     * last_test_status so the card shows what the server recorded. */
    function connectVerify(card, workspace, connectionId) {
        var base = String(workspace.connections_url || "").replace(/\/$/, "");
        var url = base + "/" + encodeURIComponent(connectionId);
        connectPendingState({ step: "verifying" });
        connectSay(card, connectText("chat-connect-verifying", "Verifying the connection…"));
        return connectRequest(url + "/test", { method: "POST" }).then(function (test) {
            var fallback = test.data && test.data.outcome ? String(test.data.outcome) : "unverified";
            if (!test.ok) return { ok: false, status: fallback, url: url };
            return connectRequest(url, {}).then(function (record) {
                var status = record.ok && record.data && record.data.last_test_status
                    ? String(record.data.last_test_status) : fallback;
                return { ok: true, status: status, url: url };
            });
        });
    }

    function connectContinueTurn(pending, profile, status) {
        if (typeof window.sendConnectContinuation === "function") {
            window.sendConnectContinuation(pending, profile.name, status, function () {
                connectPendingState(null);
            });
            return;
        }
        var original = pending && pending.original_request ? String(pending.original_request).trim() : "";
        var text = original
            ? connectText("chat-connect-continue", "The { $name } connection is ready (verification: { $status }). Continue my original request: { $request }",
                { name: profile.name, status: status, request: original })
            : connectText("chat-connect-continue-plain", "The { $name } connection is ready (verification: { $status }). Continue with the next step.",
                { name: profile.name, status: status });
        connectPendingState(null);
        window.setTimeout(function () {
            try { if (typeof window.sendMessage === "function") window.sendMessage(text); } catch (error) {   }
        }, 600);
    }

    /* #3289 — Cancel only has meaning until the connection exists. Once the
     * card reaches the connected state there is nothing left to cancel (and a
     * DELETE would remove a connection that just started working), so the
     * control is hidden and disabled instead of staying visible with a handler
     * that returns early because the submit button is disabled. */
    function connectCancelControl(form, visible) {
        var cancel = form.querySelector("[data-gb-connect-cancel]");
        if (!cancel) return;
        cancel.disabled = !visible;
        cancel.hidden = !visible;
    }

    function connectComplete(card, form) {
        form.setAttribute("data-gb-connect-complete", "true");
        form.querySelectorAll("input").forEach(function (input) { input.disabled = true; });
        var submit = form.querySelector('button[type="submit"]');
        if (submit) {
            submit.disabled = true;
            submit.textContent = connectText("chat-connect-submit-done", "Connected");
        }
        connectCancelControl(form, false);
        card.setAttribute("data-gb-connect-state", "connected");
    }

    function connectCancel(card, form) {
        if (form.getAttribute("data-gb-connect-complete")) return;
        form.setAttribute("data-gb-connect-cancelled", "true");
        form.querySelectorAll("input").forEach(function (input) {
            input.value = "";
            input.disabled = true;
        });
        form.querySelectorAll("button").forEach(function (button) { button.disabled = true; });
        card.setAttribute("data-gb-connect-state", "cancelled");
        connectPendingState(null);
        connectSay(card, connectText("chat-connect-cancelled", "Connection setup cancelled. Nothing was saved."), "warn");
    }

    function connectSubmit(card, profile, workspace, form) {
        var secrets = {};
        var configuration = {};
        var missing = [];
        profile.fields.forEach(function (field) {
            var input = form.elements[field.id];
            if (!input) return;
            input.removeAttribute("aria-invalid");
            if (!String(input.value || "").trim()) {
                if (field.required) {
                    missing.push(field.label);
                    input.setAttribute("aria-invalid", "true");
                }
                return;
            }
            if (field.secret) secrets[field.id] = String(input.value);
            else configuration[field.id] = String(input.value);
        });
        if (missing.length) {
            connectSay(card, connectText("chat-connect-missing", "Please fill in: { $list }", { list: missing.join(", ") }), "warn");
            var invalid = form.querySelector('[aria-invalid="true"]');
            if (invalid && typeof invalid.focus === "function") invalid.focus();
            return;
        }
        var submit = form.querySelector('button[type="submit"]');
        var pending = connectPendingState({ step: "submitting" }) || connectPendingState(null);
        submit.disabled = true;
        connectCancelControl(form, false);
        connectSay(card, connectText("chat-connect-storing", "Storing the credential…"));
        connectRequest(workspace.connections_url, {
            method: "POST",
            body: {
                provider_slug: profile.id,
                display_name: connectText("chat-connect-display-name", "{ $name } connection", { name: profile.name }),
                auth_kind: profile.method,
                secrets: secrets,
                configuration: configuration,
                granted_scopes: [],
                visibility: "private",
            },
        }).then(function (result) {
            if (!result.ok) {
                submit.disabled = false;
                connectCancelControl(form, true);
                connectPendingState(null);
                var known = CONNECT_ERRORS[result.status];
                connectSay(card, known ? connectText(known[0], known[1])
                    : connectText("chat-connect-failed", "The connection could not be created. Try again."), "warn");
                return;
            }
            var id = result.data && result.data.id ? String(result.data.id) : "";
            if (!id) {
                connectPendingState(null);
                submit.disabled = false;
                connectCancelControl(form, true);
                connectSay(card, connectText("chat-connect-failed", "The connection could not be created. Try again."), "warn");
                return;
            }
            form.querySelectorAll("input").forEach(function (input) { input.value = ""; });
            submit.textContent = connectText("chat-connect-verifying", "Verifying the connection…");
            connectVerify(card, workspace, id).then(function (verify) {
                if (!verify.ok) {
                    /* A failed verify must not leave a half-configured row. */
                    var retry = function () {
                        connectPendingState(null);
                        form.querySelectorAll("input").forEach(function (input) {
                            input.disabled = false;
                        });
                        submit.disabled = false;
                        submit.textContent = connectText("chat-connect-submit", "Connect securely");
                        connectCancelControl(form, true);
                        connectSay(card, connectText("chat-connect-verify-failed",
                            "Verification failed ({ $status }). Nothing was kept; try again.",
                            { status: verify.status }), "warn");
                    };
                    connectRequest(verify.url, { method: "DELETE" }).then(retry, retry);
                    return;
                }
                connectComplete(card, form);
                connectSay(card, connectText("chat-connect-verified",
                    "Connection created. Last test status: { $status }.", { status: verify.status }), "ok");
                connectContinueTurn(pending, profile, verify.status);
            }).catch(function () {
                connectComplete(card, form);
                connectSay(card, connectText("chat-connect-verify-unavailable",
                    "Connection created, but verification could not run. Continue in chat."), "warn");
                connectContinueTurn(pending, profile, connectText("chat-connect-unverified", "unverified"));
            });
        }).catch(function () {
            submit.disabled = false;
            connectCancelControl(form, true);
            connectPendingState(null);
            connectSay(card, connectText("chat-connect-failed",
                "The connection could not be created. Try again."), "warn");
        });
    }


    window.GBConnectFlow = { submit: connectSubmit, cancel: connectCancel };
})();
