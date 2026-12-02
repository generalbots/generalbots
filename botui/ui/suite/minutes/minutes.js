if (window.GBAppLifecycle) GBAppLifecycle.begin("minutes");
"use strict";

(function() {
    function activateTab(btn) {
        document.querySelectorAll("[data-tab-trigger]").forEach(function(b) {
            b.classList.toggle("active", b === btn);
        });
    }
    document.body.addEventListener("click", function(e) {
        var t = e.target.closest("[data-tab-trigger]");
        if (t) activateTab(t);
    });

    // #3042 — the page's fetches carried no Authorization, so the server
    // resolved the nil branch for writes while htmx fragments (which do send
    // the JWT) read the real branch; rows then disappeared for the peer.
    function isJwt(value) {
        return typeof value === "string" && value.split(".").length === 3;
    }
    function minToken() {
        var candidates = [];
        try {
            if (typeof window.getGBAccessToken === "function") {
                candidates.push(window.getGBAccessToken());
            }
        } catch (_) { /* accessor may throw before boot */ }
        try {
            candidates.push(localStorage.getItem("gb-ws-token"));
            candidates.push(localStorage.getItem("gb-access-token"));
        } catch (_) { /* storage may be unavailable */ }
        // The opaque `gb_<uuid>_<ts>` login token cannot be verified for a
        // branch; prefer a JWT-shaped token whenever one is stored (#3042).
        for (var i = 0; i < candidates.length; i += 1) {
            if (isJwt(candidates[i])) return candidates[i];
        }
        for (var j = 0; j < candidates.length; j += 1) {
            if (candidates[j]) return candidates[j];
        }
        return "";
    }
    function minHeaders(extra) {
        var headers = extra || {};
        var token = minToken();
        if (token) headers.Authorization = "Bearer " + token;
        return headers;
    }

    window.openMinModal = function(id) {
        var m = document.getElementById(id);
        if (m) m.hidden = false;
    };
    // An htmx fragment swapped into a modal does not open it by itself, so
    // Presença/Editar/+Agendar appeared to do nothing.
    document.body.addEventListener("htmx:afterSwap", function(e) {
        var target = e.detail && e.detail.target;
        if (!target || !target.closest) return;
        var modal = target.closest(".min-modal");
        if (modal) modal.hidden = false;
    });
    window.closeMinModal = function(id) {
        var m = document.getElementById(id);
        if (m) m.hidden = true;
    };
    document.body.addEventListener("click", function(e) {
        var backdrop = e.target.closest(".min-modal");
        if (backdrop && e.target === backdrop) backdrop.hidden = true;
    });

    function collectForm(form) {
        var data = {};
        Array.prototype.forEach.call(form.elements, function(el) {
            if (!el.name || el.disabled) return;
            if (el.type === "checkbox" || el.type === "radio") {
                if (el.checked) data[el.name] = el.value;
            } else if (el.type === "number" && el.value !== "") {
                data[el.name] = Number(el.value);
            } else if (el.name) {
                data[el.name] = el.value;
            }
        });
        return data;
    }

    // #3042 — htmx.trigger("#min-content","load") never refetched, so a new
    // row appeared only after Atualizar. Reload the fragment the save affects.
    function refreshAfterSave(endpoint, id) {
        if (!window.htmx) return;
        if (endpoint.indexOf("/attendance/") !== -1 && id) {
            htmx.ajax("GET", "/suite/minutes/fragments/attendance/" + encodeURIComponent(id), {
                target: "#min-attendance-modal",
                swap: "innerHTML",
            });
            return;
        }
        if (endpoint.indexOf("/document") !== -1) {
            htmx.ajax("GET", "/suite/minutes/fragments/documents", {
                target: "#min-documents-body",
                swap: "innerHTML",
            });
            return;
        }
        if (endpoint.indexOf("/meeting") !== -1) {
            htmx.ajax("GET", "/suite/minutes/fragments/upcoming", {
                target: "#min-content",
                swap: "innerHTML",
            });
        }
    }

    function showMinuteResult(ok, msg) {
        var el = document.getElementById("min-content");
        if (el) {
            var note = document.createElement("div");
            note.className = "min-toast " + (ok ? "min-toast-ok" : "min-toast-err");
            note.textContent = msg;
            el.parentNode.insertBefore(note, el);
            setTimeout(function() { note.remove(); }, 4000);
        }
    }

    window.submitMinuteForm = function(event, endpoint) {
        event.preventDefault();
        var form = event.target;
        var data = collectForm(form);
        fetch(endpoint, {
            method: "POST",
            headers: minHeaders({ "Content-Type": "application/json" }),
            body: JSON.stringify(data)
        })
            .then(function(r) {
                return r.text().then(function(text) {
                    var body = null;
                    try { body = JSON.parse(text); } catch (_) { body = null; }
                    if (!r.ok) {
                        var reason = (body && (body.error || body.message))
                            || (text && text.trim().slice(0, 160))
                            || ("HTTP " + r.status);
                        throw new Error(reason);
                    }
                    return body || {};
                });
            })
            .then(function(resp) {
                if (resp && resp.ok) {
                    showMinuteResult(true, "Salvo com sucesso.");
                    form.closest(".min-modal").hidden = true;
                    form.reset();
                    refreshAfterSave(endpoint, null);
                } else {
                    showMinuteResult(false, "Erro: " + ((resp && resp.error) || "falha"));
                }
            })
            .catch(function(err) {
                console.error(err);
                showMinuteResult(false, "Erro: " + (err && err.message ? err.message : "falha"));
            });
        return false;
    };

    window.submitMinuteFormWithId = function(event, idFieldId, endpointPrefix) {
        event.preventDefault();
        var form = event.target;
        var idVal = document.getElementById(idFieldId).value.trim();
        if (!idVal) { showMinuteResult(false, "Informe o ID."); return false; }
        var data = collectForm(form);
        delete data.meeting_id;
        delete data.document_id;
        fetch(endpointPrefix + encodeURIComponent(idVal), {
            method: "POST",
            headers: minHeaders({ "Content-Type": "application/json" }),
            body: JSON.stringify(data)
        })
            .then(function(r) {
                return r.text().then(function(text) {
                    var body = null;
                    try { body = JSON.parse(text); } catch (_) { body = null; }
                    if (!r.ok) {
                        var reason = (body && (body.error || body.message))
                            || (text && text.trim().slice(0, 160))
                            || ("HTTP " + r.status);
                        throw new Error(reason);
                    }
                    return body || {};
                });
            })
            .then(function(resp) {
                if (resp && resp.ok) {
                    showMinuteResult(true, "Salvo com sucesso.");
                    form.closest(".min-modal").hidden = true;
                    form.reset();
                    refreshAfterSave(endpointPrefix, idVal);
                } else {
                    showMinuteResult(false, "Erro: " + ((resp && resp.error) || "falha"));
                }
            })
            .catch(function(err) {
                console.error(err);
                showMinuteResult(false, "Erro: " + (err && err.message ? err.message : "falha"));
            });
        return false;
    };
})();
