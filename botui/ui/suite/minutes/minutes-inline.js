"use strict";
/*
 * #3537 — decisions and follow-ups are captured inside the meeting itself.
 *
 * The same .min-meeting fragment renders in the Minutes app and in Meet, so
 * one delegated handler owns both inline forms. It saves through the existing
 * minutes forms API and reloads only that meeting, leaving the surrounding
 * window (and the open call) untouched.
 */
(function (window) {
    var doc = window.document;
    var SELECTOR = "[data-minutes-inline-form]";

    function tr(key, fallback) {
        return window.gbT ? window.gbT(key, fallback) : fallback;
    }

    function csrfToken() {
        var match = String(doc.cookie || "").match(/(?:^|;\s*)csrf_token=([^;]+)/);
        return match ? decodeURIComponent(match[1]) : "";
    }

    function accessToken() {
        var candidates = [];
        try {
            if (window.GBSession && typeof window.GBSession.token === "function") {
                candidates.push(window.GBSession.token());
            }
            if (typeof window.getGBAccessToken === "function") {
                candidates.push(window.getGBAccessToken());
            }
            candidates.push(window.localStorage.getItem("gb-ws-token"));
            candidates.push(window.localStorage.getItem("gb-access-token"));
        } catch (_) { /* storage can be blocked; the cookie still authenticates */ }
        for (var i = 0; i < candidates.length; i += 1) {
            if (candidates[i]) return candidates[i];
        }
        return "";
    }

    function collect(form) {
        var data = {};
        Array.prototype.forEach.call(form.elements || [], function (field) {
            if (!field.name || field.disabled) return;
            if (field.type === "checkbox" || field.type === "radio") {
                if (field.checked) data[field.name] = field.value;
            } else if (field.type === "number" && field.value !== "") {
                data[field.name] = Number(field.value);
            } else {
                data[field.name] = field.value;
            }
        });
        return data;
    }

    function setStatus(form, text, ok) {
        var status = form.querySelector(".min-inline-status");
        if (!status) return;
        status.textContent = text;
        status.setAttribute("data-state", ok ? "ok" : "err");
    }

    function endpoint(form) {
        return form.getAttribute("data-minutes-endpoint") || "";
    }

    function refresh(form) {
        var root = form.closest(".min-meeting");
        if (!root) return;
        var id = root.getAttribute("data-meeting-id") || "";
        if (!id) return;
        if (window.htmx && typeof window.htmx.ajax === "function") {
            window.htmx.ajax("GET", "/suite/minutes/fragments/meeting/" + encodeURIComponent(id), {
                target: root,
                swap: "outerHTML",
            });
            return;
        }
        if (typeof window.loadMeetMinutes === "function") window.loadMeetMinutes();
    }

    function submit(event) {
        var form = event && event.target && event.target.closest
            ? event.target.closest(SELECTOR)
            : null;
        if (!form) return;
        if (event.preventDefault) event.preventDefault();
        var url = endpoint(form);
        if (!url) return;
        var button = form.querySelector('button[type="submit"]');
        if (button) button.disabled = true;
        setStatus(form, tr("minutes-inline-saving", "Saving…"), true);
        var headers = { "Content-Type": "application/json" };
        var token = accessToken();
        if (token) headers.Authorization = "Bearer " + token;
        var csrf = csrfToken();
        if (csrf) headers["X-CSRF-Token"] = csrf;
        window.fetch(url, {
            method: "POST",
            credentials: "same-origin",
            headers: headers,
            body: JSON.stringify(collect(form)),
        })
            .then(function (response) {
                return response.text().then(function (text) {
                    var body = null;
                    try { body = JSON.parse(text); } catch (_) { body = null; }
                    if (!response.ok) {
                        throw new Error((body && (body.error || body.message))
                            || (text && text.trim().slice(0, 160))
                            || ("HTTP " + response.status));
                    }
                    return body || {};
                });
            })
            .then(function () {
                setStatus(form, tr("minutes-inline-saved", "Saved."), true);
                if (typeof form.reset === "function") form.reset();
                refresh(form);
            })
            .catch(function (error) {
                if (button) button.disabled = false;
                setStatus(form, tr("minutes-inline-error", "Could not save. Try again."), false);
                if (window.console && window.console.error) window.console.error(error);
            });
    }

    window.minutesInlineSubmit = submit;
    doc.addEventListener("submit", submit);
})(window);
