"use strict";

/*
 * #3219 — cross-app entity links and the one "Related" panel.
 *
 * Grammar: gb://<kind>/<id>. The kind decides the app and the deep-link key;
 * the server (`GET /api/links`, `GET /api/ui/links`) decides what is related
 * and whether the caller may read it. This module never invents a relation,
 * never trusts a raw path, and opens everything inside the desktop shell.
 */
(function () {
    // The suite re-injects app fragments into one document; without this guard
    // every navigation would add another set of document listeners.
    if (window.GBLinks) {
        window.GBLinks.scan(document);
        return;
    }
    var KINDS = {
        contact: { app: "xrm", param: "person_id" },
        person: { app: "people", param: "person_id" },
        deal: { app: "xrm", param: "deal_id" },
        lead: { app: "xrm", param: "deal_id" },
        account: { app: "xrm", param: "deal_id" },
        goal: { app: "goals", param: "okr_id" },
        key_result: { app: "goals", param: "kr_id" },
        task: { app: "tasks", param: "task_id" },
        ticket: { app: "tickets", param: "ticket_id" },
        document: { app: "docs", param: "id" },
        message: { app: "mail", param: "message_id" },
        event: { app: "calendar", param: "event_id" },
        sheet: { app: "sheet", param: "file_id" },
        project: { app: "project", param: "project_id" },
        product: { app: "pos", param: "product_id" },
        branch: { app: "retail", param: "branch_id" },
        supplier: { app: "retail", param: "supplier_id" }
    };
    var MAX_LINK = 512;
    var MAX_ID = 128;

    function t(key, fallback) {
        return typeof window.gbT === "function" ? window.gbT(key, fallback) : fallback;
    }

    function validId(id) {
        return !!id && id.length <= MAX_ID && id.indexOf("..") === -1 &&
            /^[A-Za-z0-9._@-]+$/.test(id);
    }

    /* Parses gb://<kind>/<id>. Returns null for anything else. */
    function parse(text) {
        if (typeof text !== "string") return null;
        var value = text.trim();
        if (!value || value.length > MAX_LINK || value.indexOf("gb://") !== 0) return null;
        var rest = value.slice(5);
        var slash = rest.indexOf("/");
        if (slash <= 0) return null;
        var kindName = rest.slice(0, slash).toLowerCase();
        var kind = KINDS[kindName] ? kindName : null;
        if (!kind) {
            if (kindName === "opportunity" || kindName === "opportunities") kind = "deal";
            else if (kindName === "objective" || kindName === "objectives") kind = "goal";
            else if (kindName === "doc" || kindName === "docs") kind = "document";
            else if (kindName === "mail") kind = "message";
            else if (kindName === "calendar") kind = "event";
            else return null;
        }
        var id = rest.slice(slash + 1);
        if (!validId(id)) return null;
        return { kind: kind, id: id, app: KINDS[kind].app, param: KINDS[kind].param };
    }

    function build(kind, id) {
        if (!KINDS[kind] || !validId(id)) return "";
        return "gb://" + kind + "/" + id;
    }

    /* Subject form the API accepts: <kind>:<id> (or gb://<kind>/<id>). */
    function subject(kind, id) {
        if (!kind) return "";
        var link = parse("gb://" + kind + "/" + id);
        if (link) return link.kind + ":" + link.id;
        return typeof id === "string" && id.indexOf("gb://") === 0 ? id : "";
    }

    /* Resolves the parent objective of a single-ID key-result link through the
       authorized key-result read, so Goals receives both okr_id and kr_id.
       Older callers that only have kr_id still work server-side; this just
       carries the full pair whenever the lookup succeeds. */
    function openKeyResult(reference, navigate) {
        var fallback = function () {
            navigate({ kr_id: reference.id });
        };
        var fetchFn = window.fetch || (typeof fetch === "function" ? fetch : null);
        if (!fetchFn) { fallback(); return; }
        fetchFn("/api/goals/key-results/" + encodeURIComponent(reference.id), {
            headers: authHeaders(),
            credentials: "same-origin"
        }).then(function (response) {
            return response && response.ok ? response.json() : null;
        }).then(function (payload) {
            var entity = payload && (payload.entity || payload.key_result || payload);
            var objectiveId = entity && entity.objective_id ? String(entity.objective_id) : "";
            navigate(objectiveId
                ? { okr_id: objectiveId, kr_id: reference.id }
                : { kr_id: reference.id });
        }).catch(function () { fallback(); });
    }

    /* Opens one entity inside the desktop shell — never a raw HTML file. */
    function open(link) {
        var reference = parse(link);
        if (!reference) {
            toast(t("links-open-failed", "Could not open that link."), "warning");
            return false;
        }
        var params = {};
        params[reference.param] = reference.id;
        var navigate = window.openDeepLink ||
            (window.WindowManager && window.WindowManager.openDeepLink);
        if (typeof navigate !== "function") {
            toast(t("links-open-failed", "Could not open that link."), "warning");
            return false;
        }
        if (reference.kind === "key_result") {
            openKeyResult(reference, function (resolved) {
                navigate(reference.app, resolved);
            });
            return true;
        }
        navigate(reference.app, params);
        return true;
    }

    function toast(message, kind) {
        if (window.GBToasts && typeof window.GBToasts.show === "function") {
            window.GBToasts.show(t("links-related-title", "Related"), message, kind || "info");
        }
    }

    function translate(root) {
        try {
            if (window.i18n && typeof window.i18n.translatePage === "function") {
                window.i18n.translatePage(root || document);
            } else if (window.i18n && typeof window.i18n.translate === "function") {
                window.i18n.translate(root || document);
            }
        } catch (err) {
            if (window.gbLogError) window.gbLogError(err, "GBLinks.translate");
        }
    }

    function hostFor(container) {
        if (!container) return null;
        var host = container.querySelector("[data-gb-related-host]");
        if (host) return host;
        host = document.createElement("div");
        host.className = "gb-related-host";
        host.setAttribute("data-gb-related-host", "");
        host.setAttribute("role", "status");
        host.setAttribute("aria-live", "polite");
        container.appendChild(host);
        return host;
    }

    /* Mounts the shared panel fragment for one subject into a container.
       Accepts gb://<kind>/<id> or <kind>:<id> (and <app>:<kind>:<id>). */
    function mount(container, rawSubject) {
        var element = typeof container === "string" ? document.querySelector(container) : container;
        var value = typeof rawSubject === "string" ? rawSubject.trim() : "";
        if (!element || !value) return;
        var reference = parse(value);
        if (!reference) {
            var parts = value.split(":");
            var kindIndex = parts.length === 3 ? 1 : 0;
            reference = parse("gb://" + parts[kindIndex] + "/" + parts[parts.length - 1]);
        }
        if (!reference) return;
        var host = hostFor(element);
        if (!host) return;
        var subjectValue = reference.kind + ":" + reference.id;
        element.setAttribute("data-gb-related", subjectValue);
        host.setAttribute("data-gb-subject", subjectValue);
        var url = "/api/ui/links?subject=" + encodeURIComponent(reference.kind + ":" + reference.id);
        if (window.htmx && typeof window.htmx.ajax === "function") {
            var request = window.htmx.ajax("GET", url, { target: host, swap: "innerHTML" });
            if (request && typeof request.then === "function") {
                request.then(function () { translate(host); });
            } else {
                window.setTimeout(function () { translate(host); }, 80);
            }
            return;
        }
        fetch(url, { headers: authHeaders() })
            .then(function (response) { return response.ok ? response.text() : ""; })
            .then(function (html) {
                if (!html) return;
                host.innerHTML = html;
                translate(host);
            })
            .catch(function (err) {
                if (window.gbLogError) window.gbLogError(err, "GBLinks.mount");
            });
    }

    function authHeaders() {
        var security = window.GBSecurity;
        return security && typeof security.buildAuthHeaders === "function"
            ? security.buildAuthHeaders({})
            : {};
    }

    /* Scans declarative mounts: <div data-gb-related="contact:<id>">. */
    function scan(root) {
        var scope = root || document;
        var nodes = scope.querySelectorAll("[data-gb-related]");
        Array.prototype.forEach.call(nodes, function (node) {
            var subject = node.getAttribute("data-gb-related");
            if (!subject) return;
            // A detail surface is swapped by HTMX; mount again once the host
            // that carried the previous panel is gone.
            var host = node.querySelector("[data-gb-related-host]");
            if (host && node.getAttribute("data-gb-related-bound") === subject) return;
            node.setAttribute("data-gb-related-bound", subject);
            mount(node, subject);
        });
    }

    function xrmSubject(event) {
        var detail = event && event.detail ? event.detail : {};
        var entity = String(detail.entity || "").toLowerCase();
        var kind = ({ lead: "lead", deal: "deal", opportunity: "deal", contact: "contact", account: "account" })[entity];
        return kind && detail.id ? kind + ":" + detail.id : "";
    }

    /* Panel mounts driven by each app's own "record opened" event. */
    function wireEvents() {
        document.addEventListener("crm:record-opened", function (event) {
            var subject = xrmSubject(event);
            if (subject) mount("#record-detail-panel", subject);
        });
        document.addEventListener("ticket:opened", function (event) {
            var id = event && event.detail ? event.detail.id : "";
            if (id) mount("#ticket-detail", "ticket:" + id);
        });
        document.addEventListener("task:opened", function (event) {
            var id = event && event.detail ? event.detail.id : "";
            if (id) mount("#task-detail-content", "task:" + id);
        });
        document.addEventListener("goal:opened", function (event) {
            var id = event && event.detail ? event.detail.id : "";
            if (id) mount("#objective-details", "goal:" + id);
        });
        document.addEventListener("calendar:event-opened", function (event) {
            var id = event && event.detail ? event.detail.id : "";
            if (id) mount("#event-popup", "event:" + id);
        });
        document.addEventListener("gb:deep-link", function () { scan(document); });
        if (window.htmx) {
            document.addEventListener("htmx:afterSwap", function (event) {
                var target = event && event.detail ? event.detail.target : null;
                scan(target || document);
                if (target) linkify(target);
            });
        }
    }

    /* Turns gb:// tokens in chat answers into in-suite buttons (text nodes
       only, no innerHTML, so sanitized markup is never re-parsed). */
    var SKIP = "a,code,pre,button,textarea,input,select,[contenteditable='true'],[data-gb-link]";
    function linkifyTextNode(node) {
        var text = node.nodeValue || "";
        var index = text.indexOf("gb://");
        if (index === -1) return;
        var fragment = document.createDocumentFragment();
        var cursor = 0;
        while (index !== -1) {
            var match = /^gb:\/\/[A-Za-z0-9._@-]+\/[A-Za-z0-9._@-]+/.exec(text.slice(index));
            if (!match) break;
            var reference = parse(match[0]);
            if (!reference) {
                index = text.indexOf("gb://", index + 5);
                continue;
            }
            if (index > cursor) fragment.appendChild(document.createTextNode(text.slice(cursor, index)));
            var button = document.createElement("button");
            button.type = "button";
            button.className = "gb-inline-link";
            button.setAttribute("data-gb-link", match[0]);
            button.textContent = match[0];
            fragment.appendChild(button);
            cursor = index + match[0].length;
            index = text.indexOf("gb://", cursor);
        }
        if (cursor === 0) return;
        if (cursor < text.length) fragment.appendChild(document.createTextNode(text.slice(cursor)));
        if (node.parentNode) node.parentNode.replaceChild(fragment, node);
    }

    function linkify(root) {
        var scope = root || document;
        if (!scope.querySelectorAll) return;
        var walker = document.createTreeWalker(scope, NodeFilter.SHOW_TEXT, {
            acceptNode: function (node) {
                if (!node.nodeValue || node.nodeValue.indexOf("gb://") === -1) return NodeFilter.FILTER_REJECT;
                if (node.parentElement && node.parentElement.closest(SKIP)) return NodeFilter.FILTER_REJECT;
                return NodeFilter.FILTER_ACCEPT;
            }
        });
        var nodes = [];
        while (walker.nextNode()) nodes.push(walker.currentNode);
        nodes.forEach(linkifyTextNode);
    }

    function observeLinks() {
        var container = document.getElementById("messages") || document.getElementById("chat-messages");
        if (!container || typeof MutationObserver !== "function") return;
        var pending = null;
        var observer = new MutationObserver(function (mutations) {
            var added = mutations.some(function (m) { return m.addedNodes && m.addedNodes.length; });
            if (!added || pending) return;
            pending = window.requestAnimationFrame(function () {
                pending = null;
                linkify(container);
            });
        });
        observer.observe(container, { childList: true, subtree: true });
        linkify(container);
    }

    document.addEventListener("click", function (event) {
        var trigger = event.target && event.target.closest ? event.target.closest("[data-gb-link]") : null;
        if (!trigger) return;
        event.preventDefault();
        open(trigger.getAttribute("data-gb-link"));
    });

    document.addEventListener("keydown", function (event) {
        if (event.key !== "Enter" && event.key !== " ") return;
        var trigger = event.target && event.target.closest ? event.target.closest("[data-gb-link]") : null;
        if (!trigger) return;
        event.preventDefault();
        open(trigger.getAttribute("data-gb-link"));
    });

    window.GBLinks = {
        parse: parse,
        build: build,
        subject: subject,
        open: open,
        mount: mount,
        scan: scan,
        linkify: linkify
    };

    function init() {
        wireEvents();
        scan(document);
        linkify(document);
        observeLinks();
    }

    if (document.readyState === "loading") {
        document.addEventListener("DOMContentLoaded", init);
    } else {
        init();
    }
})();
