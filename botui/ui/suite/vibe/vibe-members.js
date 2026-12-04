"use strict";

    // #2093 — translated text with an authored English fallback. When the
    // catalogue has no entry the fallback is returned with its placeholders
    // filled in, so a missing key never shows `{ name }` to the user.
    function t(key, fallback, params) {
        const value = window.gbT ? window.gbT(key, fallback, params) : fallback;
        if (value !== fallback || !params) return value;
        return Object.keys(params).reduce(function (text, name) {
            return text.replace(new RegExp("\\{\\s*" + name + "\\s*\\}", "g"), params[name]);
        }, fallback);
    }


(function () {
    var currentProjectId = null;
    var selectedMemberId = null;   // resolved UUID from the typeahead
    var selectedTransferId = null; // resolved UUID from the transfer typeahead

    function projectId() {
        if (currentProjectId) return currentProjectId;
        if (typeof window.currentProjectId !== "undefined" && window.currentProjectId) {
            currentProjectId = window.currentProjectId;
        }
        return currentProjectId;
    }

    async function api(path, options) {
        options = options || {};
        options.headers = Object.assign({}, options.headers || {});
        var token =
            (typeof window.getGBAccessToken === "function" && window.getGBAccessToken()) ||
            localStorage.getItem("token") ||
            localStorage.getItem("id_token") ||
            localStorage.getItem("gb-access-token") ||
            sessionStorage.getItem("gb-access-token") ||
            "";
        if (token) options.headers.Authorization = "Bearer " + token;
        var resp = await fetch(path, options);
        var data;
        try {
            data = await resp.json();
        } catch (e) {
            data = { success: false, error: "invalid response" };
        }
        if (!resp.ok) {
            data.http_status = resp.status;
        }
        return data;
    }

    function esc(s) {
        var div = document.createElement("div");
        div.textContent = s == null ? "" : String(s);
        return div.innerHTML;
    }

    function displayName(m) {
        if (m.group_name) return "group " + m.group_name;
        if (m.user_name) return m.user_name;
        if (m.email) return m.email;
        return "member";
    }

    function renderMembers(members) {
        var listEl = document.getElementById("vibeMembersList");
        if (members.length === 0) {
            listEl.innerHTML = "<div style='color:var(--id-muted);font-size: var(--id-text-xs);'>No members yet. Add a member below.</div>";
            return;
        }
        var roleBadge = { owner: "#f7b500", admin: "#4a9eff", developer: "#84d669", viewer: "#888" };
        listEl.innerHTML = members.map(function (m) {
            var color = roleBadge[m.role] || "#888";
            return "<div style='display:flex;justify-content:space-between;align-items:center;padding:8px 0;border-bottom:1px solid var(--border,var(--id-ink));font-size: var(--id-text-xs);'>"
                + "<span style='color:var(--text,var(--id-gray-100));'>"
                + (m.user_name ? "<span style='font-weight:600;'>" + esc(m.user_name) + "</span>"
                    + (m.email ? " <span style='color:var(--text-muted,var(--id-muted));'>· " + esc(m.email) + "</span>" : "")
                    : esc(displayName(m)))
                + "</span>"
                + "<span style='color:" + color + ";text-transform:uppercase;font-size: var(--id-text-xs);font-weight:700;'>" + esc(m.role) + "</span>"
                + "</div>";
        }).join("");
    }

    async function load() {
        var listEl = document.getElementById("vibeMembersList");
        var pid = projectId();
        if (!pid) {
            listEl.innerHTML = "<div style='color:var(--id-muted);font-size: var(--id-text-xs);'>No project selected. Create a project first.</div>";
            return;
        }
        listEl.innerHTML = "<div style='color:var(--id-muted);font-size: var(--id-text-xs);'>Loading…</div>";
        var data = await api("/api/vibe/projects/" + pid + "/members");
        if (!data.success) {
            listEl.innerHTML = "<div style='color:var(--id-danger-icon);font-size: var(--id-text-xs);'>" + esc(data.error || t("vibe-members-load-failed", "Failed to load members")) + "</div>";
            return;
        }
        loadMeter(pid);
        renderMembers(data.members || []);
    }

    // ---- typeahead ----------------------------------------------------------

    function suggestionsFor(inputId, boxId, onPick) {
        var input = document.getElementById(inputId);
        var box = document.getElementById(boxId);
        if (!input || !box) return;
        var timer = null;

        input.addEventListener("input", function () {
            clearTimeout(timer);
            var q = input.value.trim();
            if (q.length < 2) {
                box.style.display = "none";
                box.innerHTML = "";
                return;
            }
            timer = setTimeout(function () {
                api("/api/vibe/users/search?q=" + encodeURIComponent(q)).then(function (data) {
                    var users = (data && data.users) || [];
                    if (!users.length) {
                        box.innerHTML = "<div style='padding:8px 10px;color:var(--id-muted);font-size: var(--id-text-xs);'>No users found</div>";
                        box.style.display = "block";
                        return;
                    }
                    box.innerHTML = users.map(function (u) {
                        var label = u.username + (u.email ? " · " + u.email : "");
                        return "<div data-id='" + esc(u.id) + "' style='padding:8px 10px;cursor:pointer;font-size: var(--id-text-xs);color:var(--text,var(--id-gray-100));border-bottom:1px solid var(--border,var(--id-ink));'>"
                            + "<span style='font-weight:600;'>" + esc(u.username) + "</span>"
                            + " <span style='color:var(--text-muted,var(--id-muted));'>" + esc(u.email) + "</span></div>";
                    }).join("");
                    box.style.display = "block";
                });
            }, 250);
        });

        box.addEventListener("click", function (e) {
            var row = e.target.closest("[data-id]");
            if (!row) return;
            var id = row.getAttribute("data-id");
            input.value = row.querySelector("span").textContent;
            box.style.display = "none";
            box.innerHTML = "";
            onPick(id);
        });

        document.addEventListener("click", function (e) {
            if (!input.contains(e.target) && !box.contains(e.target)) {
                box.style.display = "none";
            }
        });
    }

    function setupSuggest() {
        suggestionsFor("vibeMemberTarget", "vibeMemberSuggest", function (id) {
            selectedMemberId = id;
        });
        suggestionsFor("vibeTransferTarget", "vibeTransferSuggest", function (id) {
            selectedTransferId = id;
        });
    }

    // ---- actions ------------------------------------------------------------

    function notifyMembers(message, kind) {
        if (window.GBToasts && typeof window.GBToasts.show === "function") {
            window.GBToasts.show("Members", String(message), kind || "error");
            return;
        }
        if (window.GBModal && typeof window.GBModal.alert === "function") {
            window.GBModal.alert(String(message), "Members");
        }
    }

    function confirmMembers(message, title) {
        if (window.GBModal && typeof window.GBModal.confirm === "function") {
            return new Promise(function (resolve) {
                window.GBModal.confirm(String(message), title || "Confirm", function () { resolve(true); }, function () { resolve(false); });
            });
        }
        return Promise.resolve(false);
    }

    async function add() {
        var pid = projectId();
        if (!pid) return;
        var kind = document.getElementById("vibeMemberKind").value;
        var role = document.getElementById("vibeMemberRole").value;
        var target = kind === "group"
            ? document.getElementById("vibeMemberTarget").value.trim()
            : (selectedMemberId || document.getElementById("vibeMemberTarget").value.trim());
        if (!target) {
            notifyMembers(t("vibe-members-choose-target", "Choose a user or enter a group name first."), "warning");
            return;
        }
        var path = kind === "group"
            ? "/api/vibe/projects/" + pid + "/members/group/" + encodeURIComponent(target)
            : "/api/vibe/projects/" + pid + "/members/" + encodeURIComponent(target);
        var data = await api(path, {
            method: "PUT",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({ role: role })
        });
        if (data.success) {
            document.getElementById("vibeMemberTarget").value = "";
            selectedMemberId = null;
            await load();
        } else {
            notifyMembers(data.error || t("vibe-members-add-failed", "Failed to add member"), "error");
        }
    }

    async function transfer() {
        var pid = projectId();
        if (!pid) return;
        var target = selectedTransferId || document.getElementById("vibeTransferTarget").value.trim();
        if (!target) {
            notifyMembers(t("vibe-members-choose-owner", "Choose a new owner first."), "warning");
            return;
        }
        var label = document.getElementById("vibeTransferTarget").value.trim();
        var ok = await confirmMembers(t("vibe-members-transfer-confirm", "Transfer ownership of this project to {name}?", { name: label }), t("vibe-members-transfer-title", "Transfer ownership"));
        if (!ok) return;
        var data = await api("/api/vibe/projects/" + pid + "/members/transfer-ownership", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({ user_id: target })
        });
        if (data.success) {
            document.getElementById("vibeTransferTarget").value = "";
            selectedTransferId = null;
            await load();
        } else {
            notifyMembers(data.error || t("vibe-members-transfer-failed", "Transfer failed"), "error");
        }
    }

    async function loadMeter(pid) {
        var el = document.getElementById("vibeMeterUsage");
        if (!el) return;
        el.textContent = t("vibe-members-loading-usage", "Loading usage…");
        var data = await api("/api/vibe/projects/" + pid + "/metering");
        if (!data.success || !data.summary) {
            el.textContent = "";
            return;
        }
        var s = data.summary;
        var rows = s.rows || [];
        if (rows.length === 0) {
            el.textContent = t("vibe-members-usage-empty", "Usage: 0 minutes ({plan} plan)", { plan: s.plan });
            return;
        }
        var parts = rows.map(function (r) {
            return r.meter + ": " + Number(r.amount).toFixed(2);
        });
        el.textContent = t("vibe-members-usage", "Usage ({plan} plan): {parts}", { plan: s.plan, parts: parts.join(", ") });
    }

    function open() {
        var modal = document.getElementById("vibeMembersModal");
        if (!modal) return;
        // Floating tool window (VB6-style); falls back to in-window display
        // when the desktop shell is absent (isolated run).
        if (window.VibeWindows) window.VibeWindows.openMembers();
        modal.style.display = "flex";
        var wm = window.WindowManager;
        if (wm && !/[?&]isolated=1/.test(window.location.search)) {
            wm.focusWindow("vibe-members");
        }
        setupSuggest();
        load();
    }

    function close() {
        var modal = document.getElementById("vibeMembersModal");
        if (modal) modal.style.display = "none";
        var wm = window.WindowManager;
        if (wm && wm.getWindow("vibe-members")) wm.close("vibe-members");
    }

    document.addEventListener("gb:vibe-project", function (e) {
        if (e.detail && e.detail.id) {
            currentProjectId = e.detail.id;
        }
    });

    window.VibeMembers = { open: open, close: close, add: add, transfer: transfer };
})();
