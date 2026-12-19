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

    function isJwt(value) {
        return typeof value === "string" && value.split(".").length === 3;
    }
    function minToken() {
        var candidates = [];
        try {
            if (typeof window.getGBAccessToken === "function") {
                candidates.push(window.getGBAccessToken());
            }
        } catch (_) {   }
        try {
            candidates.push(localStorage.getItem("gb-ws-token"));
            candidates.push(localStorage.getItem("gb-access-token"));
        } catch (_) {   }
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
    document.body.addEventListener("htmx:afterSwap", function(e) {
        var target = e.detail && e.detail.target;
        if (!target || !target.closest) return;
        if (target.id === "min-documents-body") {
            var full = target.querySelector(".min-documents");
            if (full) target.replaceWith(full);
        }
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
                target: "#min-content",
                swap: "innerHTML",
            });
            return;
        }
        if (endpoint.indexOf("/sign/") !== -1) {
            htmx.ajax("GET", "/suite/minutes/fragments/signatures", {
                target: "#min-content",
                swap: "innerHTML",
            });
            return;
        }
        if (endpoint.indexOf("/action") !== -1) {
            htmx.ajax("GET", "/suite/minutes/fragments/actions", {
                target: "#min-content",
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

    function minText(key, fallback, params) {
        return typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
    }

    function minFailure(error, resp) {
        var detail = (resp && (resp.error || resp.message))
            || (error && error.message)
            || minText("minutes-error-fallback", "failed");
        return minText("minutes-save-error", "Error: {message}", { message: detail });
    }

    function showMinuteResult(ok, msg) {
        var el = document.getElementById("min-content");
        if (el) {
            var note = document.createElement("div");
            note.className = "min-toast " + (ok ? "min-toast-ok" : "min-toast-err");
            note.setAttribute("role", "status");
            note.setAttribute("aria-live", "polite");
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
                    showMinuteResult(true, minText("minutes-save-success", "Saved successfully."));
                    form.closest(".min-modal").hidden = true;
                    form.reset();
                    refreshAfterSave(endpoint, null);
                } else {
                    showMinuteResult(false, minFailure(null, resp));
                }
            })
            .catch(function(err) {
                console.error(err);
                showMinuteResult(false, minFailure(err, null));
            });
        return false;
    };

    window.submitMinuteFormWithId = function(event, idFieldId, endpointPrefix) {
        event.preventDefault();
        var form = event.target;
        var idVal = document.getElementById(idFieldId).value.trim();
        if (!idVal) { showMinuteResult(false, minText("minutes-error-id-required", "Enter the ID.")); return false; }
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
                    showMinuteResult(true, minText("minutes-save-success", "Saved successfully."));
                    form.closest(".min-modal").hidden = true;
                    form.reset();
                    refreshAfterSave(endpointPrefix, idVal);
                } else {
                    showMinuteResult(false, minFailure(null, resp));
                }
            })
            .catch(function(err) {
                console.error(err);
                showMinuteResult(false, minFailure(err, null));
            });
        return false;
    };

    // #3377 — a meeting deep link (`app://minutes?meeting_id=…`) opens that
    // meeting's Minutes directly; the historical/unlinked tabs stay reachable
    // from the tab bar, so nothing becomes undiscoverable. The same entry point
    // is used by a meeting card's "Open Minutes" button, including when the
    // Minutes window is already open (the deep link then becomes an event).
    (function initMeetingDeepLink() {
        var UUID_RE = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;
        function meetingId(value) {
            var id = value == null ? "" : String(value).trim();
            return UUID_RE.test(id) ? id : "";
        }
        function openMeeting(value) {
            var id = meetingId(value);
            if (!id) return false;
            var target = document.getElementById("min-content");
            if (!target) return false;
            var url = "/suite/minutes/fragments/meeting/" + encodeURIComponent(id);
            if (window.htmx && typeof window.htmx.ajax === "function") {
                window.htmx.ajax("GET", url, { target: "#min-content", swap: "innerHTML" });
            } else {
                return false;
            }
            return true;
        }
        window.minutesOpenMeeting = openMeeting;
        function deepLinkMeeting() {
            var id = "";
            try {
                var qs = new URLSearchParams(window.location.search);
                id = qs.get("meeting_id") || "";
            } catch (_) {   }
            if (!id && window.__gbAppParams__ && window.__gbAppParams__.meeting_id) {
                id = String(window.__gbAppParams__.meeting_id);
            }
            return meetingId(id);
        }
        function open() {
            var id = deepLinkMeeting();
            if (id) openMeeting(id);
        }
        document.addEventListener("gb:deep-link", function(event) {
            var detail = event && event.detail;
            if (!detail || !detail.params) return;
            if (detail.appId && String(detail.appId).indexOf("minutes") !== 0) return;
            openMeeting(detail.params.meeting_id);
        });
        if (document.readyState === "loading") {
            document.addEventListener("DOMContentLoaded", open, { once: true });
        } else {
            open();
        }
    })();
})();
