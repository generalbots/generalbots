(function () {
    "use strict";

    function wt(key, fallback) {
        return window.gbT ? window.gbT(key, fallback) : fallback;
    }

    function partsFor(root) {
        return {
            root: root,
            panel: root.querySelector(".members-panel"),
            toggle: root.querySelector(".panel-toggle"),
            close: root.querySelector(".panel-close"),
            content: root.querySelector(".panel-content"),
            title: root.querySelector(".panel-content h3"),
            list: root.querySelector(".members-list"),
        };
    }

    function isCollapsed(parts) {
        return !parts.panel || parts.panel.classList.contains("collapsed");
    }

    function nextSequence(parts) {
        var root = parts.root;
        root.__workspaceMembersSeq = (root.__workspaceMembersSeq || 0) + 1;
        parts.requestSeq = root.__workspaceMembersSeq;
        return parts.requestSeq;
    }

    function isSmallScreen() {
        if (window.matchMedia && window.matchMedia("(max-width: 768px)").matches) return true;
        var app = document.querySelector(".workspace-app");
        if (!app) return false;
        if (app.closest && app.closest(".gb-window-narrow")) return true;
        var width = typeof app.getBoundingClientRect === "function" ? app.getBoundingClientRect().width : app.clientWidth;
        return !!width && width <= 768;
    }

    function setExpanded(parts, expanded, options) {
        var opts = options || {};
        if (!parts.panel || !parts.toggle) return;
        parts.panel.classList.toggle("collapsed", !expanded);
        parts.toggle.setAttribute("aria-expanded", expanded ? "true" : "false");
        if (parts.content) {
            if (expanded) {
                parts.content.removeAttribute("inert");
                parts.content.setAttribute("aria-hidden", "false");
            } else {
                parts.content.setAttribute("inert", "");
                parts.content.setAttribute("aria-hidden", "true");
            }
        }
        if (!expanded) {
            nextSequence(parts);
            if (opts.returnFocus && typeof parts.toggle.focus === "function") {
                parts.toggle.focus();
            }
            return;
        }
        if (!opts.skipLoad) loadMembers(parts);
        if (opts.focusSheet && isSmallScreen() && parts.title && typeof parts.title.focus === "function") {
            parts.title.focus();
        }
    }

    function stateNode(kind, titleText, descText) {
        var wrap = document.createElement("div");
        wrap.className = "members-state members-state-" + kind;
        wrap.setAttribute("data-state", kind);
        wrap.setAttribute("role", kind === "unavailable" ? "alert" : "status");
        if (kind === "loading") {
            var label = document.createElement("span");
            label.className = "loading-placeholder";
            label.textContent = titleText;
            wrap.appendChild(label);
            return wrap;
        }
        var title = document.createElement("p");
        title.className = "members-state-title";
        title.textContent = titleText;
        wrap.appendChild(title);
        var desc = document.createElement("p");
        desc.className = "members-state-desc";
        desc.textContent = descText;
        wrap.appendChild(desc);
        return wrap;
    }

    function renderState(parts, kind) {
        if (!parts.list) return;
        parts.list.textContent = "";
        parts.list.setAttribute("aria-busy", kind === "loading" ? "true" : "false");
        var node;
        if (kind === "loading") {
            node = stateNode("loading", wt("workspace-members-loading", "Loading members..."), "");
        } else if (kind === "empty") {
            node = stateNode(
                "empty",
                wt("workspace-members-empty-title", "No members yet"),
                wt("workspace-members-empty-desc", "Invite people to collaborate in this workspace.")
            );
        } else if (kind === "restricted") {
            node = stateNode(
                "restricted",
                wt("workspace-members-restricted-title", "Membership is restricted"),
                wt("workspace-members-restricted-desc", "Your role cannot view the members of this workspace.")
            );
        } else {
            node = stateNode(
                "unavailable",
                wt("workspace-members-unavailable-title", "Members are unavailable"),
                wt("workspace-members-unavailable-desc", "The member list could not be loaded.")
            );
            var retry = document.createElement("button");
            retry.type = "button";
            retry.className = "btn-secondary btn-sm members-state-action";
            retry.textContent = wt("gb-state-retry", "Try again");
            retry.addEventListener("click", function () {
                loadMembers(parts);
            });
            node.appendChild(retry);
        }
        parts.list.appendChild(node);
    }

    function renderMembers(parts, html) {
        var doc = new DOMParser().parseFromString(html, "text/html");
        var empty = doc.querySelector(".empty-state");
        if (empty || !doc.body.textContent.trim()) {
            renderState(parts, "empty");
            return;
        }
        var header = doc.querySelector(".workspace-members-header");
        if (header && header.parentNode) header.parentNode.removeChild(header);
        var table = doc.querySelector(".members-table");
        var rows = doc.querySelectorAll(".member-row");
        if (!table && !rows.length) {
            renderState(parts, "unavailable");
            return;
        }
        if (!parts.list) return;
        parts.list.textContent = "";
        parts.list.setAttribute("aria-busy", "false");
        if (table) {
            parts.list.appendChild(document.importNode(table, true));
            translate(parts.list);
            return;
        }
        var tableWrap = document.createElement("table");
        tableWrap.className = "table members-table";
        var body = document.createElement("tbody");
        rows.forEach(function (row) {
            body.appendChild(document.importNode(row, true));
        });
        tableWrap.appendChild(body);
        parts.list.appendChild(tableWrap);
        translate(parts.list);
    }

    function translate(rootNode) {
        if (!rootNode) return;
        if (window.__gbI18nShared && typeof window.__gbI18nShared.translatePage === "function") {
            window.__gbI18nShared.translatePage(rootNode);
        } else if (window.i18n && typeof window.i18n.translatePage === "function") {
            window.i18n.translatePage(rootNode);
        }
    }

    function loadMembers(parts) {
        if (!parts.list) return;
        var seq = nextSequence(parts);
        renderState(parts, "loading");
        fetch("/api/ui/workspaces/current/members", {
            credentials: "same-origin",
            cache: "no-store",
            headers: { Accept: "text/html" },
        })
            .then(function (response) {
                if (seq !== parts.requestSeq || seq !== parts.root.__workspaceMembersSeq) return null;
                if (response.status === 401 || response.status === 403) {
                    renderState(parts, "restricted");
                    return null;
                }
                if (!response.ok) throw new Error("members-unavailable");
                return response.text();
            })
            .then(function (html) {
                if (html === null || seq !== parts.requestSeq || seq !== parts.root.__workspaceMembersSeq) return;
                renderMembers(parts, html);
            })
            .catch(function () {
                if (seq !== parts.requestSeq || seq !== parts.root.__workspaceMembersSeq) return;
                renderState(parts, "unavailable");
            });
    }

    function bind(parts) {
        parts.toggle.addEventListener("click", function () {
            var expand = isCollapsed(parts);
            setExpanded(parts, expand, { focusSheet: expand });
        });
        if (parts.close) {
            parts.close.addEventListener("click", function () {
                setExpanded(parts, false, { returnFocus: true });
            });
        }
        parts.panel.addEventListener("keydown", function (event) {
            if (event.key !== "Escape" || isCollapsed(parts)) return;
            event.preventDefault();
            event.stopPropagation();
            setExpanded(parts, false, { returnFocus: true });
        });
    }

    function initApp(root) {
        if (!root || root.__workspaceMembersReady) return;
        var parts = partsFor(root);
        if (!parts.panel || !parts.toggle) return;
        root.__workspaceMembersReady = true;
        if (parts.title) parts.panel.setAttribute("aria-labelledby", parts.title.id || "members-panel-title");
        if (parts.content) parts.toggle.setAttribute("aria-controls", parts.content.id || "members-panel-content");
        var startExpanded = !isCollapsed(parts);
        setExpanded(parts, startExpanded, { skipLoad: true });
        if (startExpanded) loadMembers(parts);
        bind(parts);
    }

    function initAll() {
        document.querySelectorAll(".workspace-app").forEach(initApp);
    }

    if (document.readyState === "loading") {
        document.addEventListener("DOMContentLoaded", initAll);
    } else {
        initAll();
    }

    if (document.body) {
        document.body.addEventListener("htmx:afterSwap", function (event) {
            if (event.target && event.target.querySelector && event.target.querySelector(".workspace-app")) {
                initAll();
            }
        });
    }

    window.workspaceMembers = {
        reload: function () {
            document.querySelectorAll(".workspace-app").forEach(function (root) {
                if (root.__workspaceMembersReady) loadMembers(partsFor(root));
            });
        },
    };
})();
