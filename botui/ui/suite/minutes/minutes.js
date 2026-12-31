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

    var saving = new WeakSet();
    function owner() {
        return JSON.stringify([window.GBSession?.credentialVersion?.(),
            window.__GB_SESSION__?.user_id, window.__GB_SESSION__?.bot_id,
            window.GBSessionIsolation?.currentScope?.()]);
    }

    window.openMinModal = function(id) {
        var m = document.getElementById(id);
        if (id === "min-doc-modal" && m) {
            var sourceNote = m.querySelector("[data-minutes-draft-source]");
            if (sourceNote) {
                if (!sourceNote.hidden) m.querySelector("form").reset();
                sourceNote.textContent = "";
                sourceNote.hidden = true;
            }
        }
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
    document.body.addEventListener("click", function(e) {
        var button = e.target.closest("[data-minutes-draft-transcript]");
        if (!button) return;
        var card = button.closest(".min-card");
        var transcript = card && card.querySelector(".min-transcript");
        if (!transcript) return;
        var modal = document.getElementById("min-doc-modal");
        if (!modal) return;
        var form = modal.querySelector("form");
        if (!form) return;
        form.elements.meeting_id.value = button.dataset.meetingId || "";
        var meeting = button.dataset.meetingTitle || button.dataset.meetingId;
        form.elements.title.value = minText("minutes-draft-title", "Meeting minutes: { $meeting }", { meeting: meeting }).replace("{ $meeting }", function() { return meeting; });
        form.elements.kind.value = "minutes";
        form.elements.content.value = transcript.textContent || "";
        var note = modal.querySelector("[data-minutes-draft-source]");
        if (note) {
            note.textContent = minText("minutes-draft-source", "Draft from transcript. Review and edit before saving.");
            note.hidden = false;
        }
        modal.hidden = false;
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
        if (endpoint.indexOf("/transcript") !== -1) {
            htmx.ajax("GET", "/suite/minutes/fragments/transcripts", {
                target: "#min-content",
                swap: "innerHTML",
            });
            return;
        }
        if (endpoint.indexOf("/action") !== -1) {
            if (typeof window.minutesLoadActions === "function") {
                window.minutesLoadActions();
            } else {
                htmx.ajax("GET", "/suite/minutes/fragments/actions", {
                    target: "#min-content",
                    swap: "innerHTML",
                });
            }
            return;
        }
        if (endpoint.indexOf("/meeting") !== -1) {
            htmx.ajax("GET", "/suite/minutes/fragments/upcoming", {
                target: "#min-content",
                swap: "innerHTML",
            });
        }
    }

    function csrfToken() {
        var match = String(document.cookie || "").match(/(?:^|;\s*)csrf_token=([^;]+)/);
        if (!match) return "";
        try { return decodeURIComponent(match[1]); }
        catch (_) { return ""; }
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

    async function save(form, endpoint, id) {
        if (saving.has(form)) return;
        var active = owner();
        var data = collectForm(form);
        if (id) {
            delete data.meeting_id;
            delete data.document_id;
        }
        var url = endpoint + (id ? encodeURIComponent(id) : "");
        var headers = { "Content-Type": "application/json" };
        if (!window.GBSession?.fetch) {
            var csrf = window.GBSecurity?.getCsrfToken?.() || csrfToken();
            if (csrf) headers["X-CSRF-Token"] = csrf;
        }
        var init = {
            method: "POST", credentials: "same-origin", mode: "same-origin", redirect: "error",
            cache: "no-store", headers: headers,
            body: JSON.stringify(data)
        };
        saving.add(form);
        try {
            var response = await (window.GBSession?.fetch ? window.GBSession.fetch(url, init) : fetch(url, init));
            var body = await response.json().catch(function () { return null; });
            if (active !== owner() || form.isConnected === false) return;
            if (!response.ok || !body || body.ok !== true) {
                showMinuteResult(false, minFailure(new Error("HTTP " + response.status), body));
                return;
            }
            showMinuteResult(true, minText("minutes-save-success", "Saved successfully."));
            var modal = form.closest(".min-modal");
            if (modal) modal.hidden = true;
            form.reset();
            refreshAfterSave(endpoint, id);
        } catch (error) {
            if (active === owner() && form.isConnected !== false) {
                showMinuteResult(false, minFailure(error, null));
            }
        } finally {
            saving.delete(form);
        }
    }

    window.submitMinuteForm = function(event, endpoint) {
        event.preventDefault();
        if (/^\/api\/minutes\/forms\/(?:meeting|action|transcript|document(?:\/[\w-]+\/save)?)$/.test(endpoint)) {
            save(event.target, endpoint, null);
        }
        return false;
    };

    window.submitMinuteFormWithId = function(event, idFieldId, endpointPrefix) {
        event.preventDefault();
        if (!["/api/minutes/forms/attendance/", "/api/minutes/forms/sign/"].includes(endpointPrefix)) return false;
        var field = document.getElementById(idFieldId);
        var idVal = field && field.value.trim();
        if (!idVal || idVal === "." || idVal === "..") {
            showMinuteResult(false, minText("minutes-error-id-required", "Enter the ID."));
            return false;
        }
        save(event.target, endpointPrefix, idVal);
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
