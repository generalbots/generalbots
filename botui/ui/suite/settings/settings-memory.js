"use strict";

(function () {
    // The old caches are plaintext and do not identify their owner.
    try {
        localStorage.removeItem("gb_user_memory_cache");
        localStorage.removeItem("gb_user_memory_enabled_cache");
    } catch (e) { /* storage disabled */ }
    var memoryEnabled = true;
    function t(key, fallback) {
        return typeof window.gbT === "function" ? window.gbT(key, fallback) : fallback;
    }
    function token() {
        try {
            if (window.GBSecurity && typeof window.GBSecurity.getToken === "function") {
                return window.GBSecurity.getToken() || "";
            }
            if (window.GBSession && typeof window.GBSession.token === "function") {
                return window.GBSession.token() || "";
            }
        } catch (e) { /* shared session unavailable */ }
        return "";
    }
    function isAuthenticated() {
        try {
            if (window.GBSession && typeof window.GBSession.isAuthenticated === "function" &&
                window.GBSession.isAuthenticated()) {
                return true;
            }
        } catch (e) { /* fall through */ }
        return !!(token() || window.__GB_COOKIE_SESSION__);
    }
    function headers(extra) {
        if (window.GBSecurity?.buildAuthHeaders) return window.GBSecurity.buildAuthHeaders(extra || {});
        var h = extra || {};
        var value = token();
        if (value) h.Authorization = "Bearer " + value;
        return h;
    }
    async function serverList() {
        if (!isAuthenticated()) return null;
        try {
            var response = await fetch("/api/user/memory", {
                headers: headers(), cache: "no-store", mode: "same-origin", redirect: "error",
            });
            if (!response.ok) return null;
            var payload = await response.json();
            return {
                entries: Array.isArray(payload.memories) ? payload.memories : [],
                // #3261 — GET already reports the master switch; absent means on.
                enabled: payload.enabled !== false,
            };
        } catch (e) {
            return null;
        }
    }
    async function serverSwitch(enabled) {
        if (!isAuthenticated()) throw new Error("no session");
        var response = await fetch("/api/user/memory-settings", {
            method: "PUT", mode: "same-origin", redirect: "error",
            headers: headers({ "Content-Type": "application/json" }),
            body: JSON.stringify({ enabled: enabled }),
        });
        if (!response.ok) throw new Error("switch failed");
        return response.json().catch(function () { return {}; });
    }
    async function serverPut(key, value, botId, oldBot) {
        if (!isAuthenticated()) throw new Error("no session");
        var response = await fetch("/api/user/memory", {
            method: "PUT", mode: "same-origin", redirect: "error",
            headers: headers({ "Content-Type": "application/json" }),
            body: JSON.stringify({ key: key, value: value, bot_id: botId || null, previous_scope: oldBot || "global" }),
        });
        if (!response.ok) throw new Error("save failed");
    }
    async function serverDelete(key, botId) {
        if (!isAuthenticated() || !key || key === "." || key === "..") throw new Error("invalid memory");
        var response = await fetch("/api/user/memory/" + encodeURIComponent(key) +
            "?scope=" + encodeURIComponent(botId || "global"), {
            method: "DELETE",
            credentials: "same-origin", mode: "same-origin", redirect: "error",
            headers: headers(),
        });
        if (!response.ok) throw new Error("delete failed");
    }
    function esc(value) {
        return String(value == null ? "" : value)
            .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
            .replace(/"/g, "&quot;");
    }
    function currentBotName() {
        return window.__INITIAL_BOT_NAME__ || "default";
    }
    function setSyncStatus(status) {
        var el = document.getElementById("gbMemorySyncStatus");
        if (el) el.textContent = status;
    }
    var entries = [];
    var loadFailed = false;
    var query = "";
    var scopeFilter = "all";
    var editing = null;
    var busy = false;
    var epoch = 0;
    var revision = 0;
    function owner() {
        return JSON.stringify([epoch, window.GBSession?.credentialVersion?.(),
            window.__GB_SESSION__?.user_id, window.GBSessionIsolation?.currentScope?.()]);
    }
    var displayedOwner = owner();
    function resetPanel() {
        epoch++;
        revision++;
        displayedOwner = owner();
        entries = [];
        loadFailed = false;
        editing = null;
        busy = false;
        memoryEnabled = false;
        query = "";
        var search = document.getElementById("gbMemorySearch");
        if (search) search.value = "";
        var status = document.getElementById("gbMemorySwitchStatus");
        if (status) status.textContent = "";
        var input = document.getElementById("gbMemoryEnabled");
        if (input) input.disabled = false;
        paintSwitch();
        renderList();
        setSyncStatus("");
    }

    // #3261 — master switch. Lives in the Memory section the server already
    // renders; injected here so the shared integrations partial stays untouched.
    function paintSwitch() {
        var input = document.getElementById("gbMemoryEnabled");
        var note = document.getElementById("gbMemoryOffNote");
        if (input) input.checked = memoryEnabled;
        if (note) {
            note.hidden = memoryEnabled;
            note.style.display = memoryEnabled ? "none" : "";
        }
    }
    function ensureSwitch() {
        var section = document.getElementById("memory-section");
        if (!section || document.getElementById("gbMemorySwitchCard")) return;
        var card = document.createElement("div");
        card.className = "setting-card";
        card.id = "gbMemorySwitchCard";
        card.innerHTML =
            '<div class="setting-row"><div class="setting-info">' +
            '<span class="setting-title" id="gbMemorySwitchTitle">' + esc(t("memory-master-title", "Use memory")) + '</span>' +
            '<span class="setting-desc" id="gbMemorySwitchHint">' +
            esc(t("memory-master-desc", "When off, the assistant neither reads nor saves memories.")) + '</span></div>' +
            '<label class="toggle"><input type="checkbox" id="gbMemoryEnabled" role="switch" ' +
            'aria-labelledby="gbMemorySwitchTitle" aria-describedby="gbMemorySwitchHint"><span class="toggle-slider"></span></label></div>' +
            '<p class="setting-desc" id="gbMemoryOffNote" hidden style="padding:0 20px 14px;">' +
            esc(t("memory-master-off-note",
                "Memory is off: new conversations start with no remembered facts and nothing new is saved. " +
                "Nothing was deleted — the facts below stay stored and come back when you turn memory on again.")) + '</p>' +
            '<div class="note" id="gbMemorySwitchStatus" role="status" aria-live="polite" aria-atomic="true" ' +
            'style="padding:0 20px 12px;"></div>';
        var first = section.querySelector(".setting-card");
        if (first) section.insertBefore(card, first);
        else section.appendChild(card);
        card.querySelector("#gbMemoryEnabled").addEventListener("change", function () {
            switchMemory(this.checked);
        });
        paintSwitch();
    }
    async function switchMemory(next) {
        var active = owner();
        if (active !== displayedOwner || !isAuthenticated()) { resetPanel(); return; }
        revision++;
        var input = document.getElementById("gbMemoryEnabled");
        var status = document.getElementById("gbMemorySwitchStatus");
        memoryEnabled = next;
        paintSwitch();
        if (input) input.disabled = true;
        if (status) status.textContent = t("memory-master-saving", "Saving…");
        try {
            await serverSwitch(next);
            if (active !== owner()) return;
            document.dispatchEvent(new CustomEvent("gb-memory-changed", { detail: { enabled: next } }));
            if (status) status.textContent = next
                ? t("memory-master-saved-on", "Memory is on: the assistant reads and saves memories again.")
                : t("memory-master-saved-off", "Memory is off: nothing is read or saved, stored facts are kept.");
        } catch (e) {
            if (active !== owner()) return;
            memoryEnabled = !next;
            paintSwitch();
            if (status) status.textContent = t("memory-master-failed", "Could not change the memory setting. Try again.");
        } finally {
            if (input && active === owner()) { input.disabled = false; input.focus(); }
        }
    }

    function filteredEntries() {
        return entries.filter(function (e) {
            if (scopeFilter === "global" && e.bot_id) return false;
            if (scopeFilter === "bot" && !e.bot_id) return false;
            if (query) {
                var q = query.toLowerCase();
                if (String(e.key || "").toLowerCase().indexOf(q) === -1 &&
                    String(e.value || "").toLowerCase().indexOf(q) === -1) return false;
            }
            return true;
        }).sort(function (a, b) {
            return new Date(b.updated_at || 0) - new Date(a.updated_at || 0);
        });
    }
    function botLabel(botId) {
        return botId ? ("bot " + String(botId).slice(0, 8)) : "global";
    }
    function renderList() {
        var list = document.getElementById("gbMemoryList");
        if (!list) return;
        var botName = document.getElementById("gbMemoryBotName");
        if (botName) botName.textContent = currentBotName();
        var items = filteredEntries();
        if (!items.length) {
            list.innerHTML = '<p class="setting-desc" style="padding:8px 0;">' +
                esc(loadFailed
                    ? t("memory-load-failed", "Could not load memories. This is not an empty list; try again.")
                    : t("memory-empty", "Nothing remembered yet. The assistant adds facts as you chat; search or filter above.")) +
                '</p>';
            return;
        }
        list.innerHTML = items.map(function (e) {
            var isEditing = editing && editing.key === e.key &&
                String(editing.botId || "") === String(e.bot_id || "");
            if (isEditing) {
                return '<div class="setting-row" data-memory-key="' + esc(e.key) + '" data-memory-bot="' + esc(e.bot_id || "") + '">' +
                    '<div class="setting-info" style="flex:1;">' +
                        '<span class="setting-title">' + esc(e.key) + '</span>' +
                        '<textarea class="input-sm gb-memory-edit-value" aria-label="' + esc(t("memory-edit-value-aria", "Edit memory value")) + '" style="width:100%;margin-top:6px;min-height:60px;">' + esc(e.value || "") + '</textarea>' +
                        '<div style="margin-top:6px;display:flex;gap:8px;align-items:center;flex-wrap:wrap;">' +
                            '<select class="input-sm gb-memory-edit-scope" aria-label="' + esc(t("memory-scope-aria", "Memory scope")) + '">' +
                                '<option value="global"' + (e.bot_id ? "" : " selected") + '>' + esc(t("settings-memory-global-all-bots", "Global (all bots)")) + '</option>' +
                                '<option value="bot"' + (e.bot_id ? " selected" : "") + '>' + esc(t("settings-memory-bot-specific", "Bot-specific")) + '</option>' +
                            '</select>' +
                            '<span class="setting-desc">[' + esc(botLabel(e.bot_id)) + ']</span>' +
                        '</div>' +
                    '</div>' +
                    '<div style="display:flex;gap:8px;align-items:flex-start;">' +
                        '<button type="button" class="btn btn-primary btn-sm gb-memory-save">' + esc(t("save", "Save")) + '</button>' +
                        '<button type="button" class="btn btn-secondary btn-sm gb-memory-cancel">' + esc(t("cancel", "Cancel")) + '</button>' +
                    '</div>' +
                '</div>';
            }
            return '<div class="setting-row" data-memory-key="' + esc(e.key) + '" data-memory-bot="' + esc(e.bot_id || "") + '">' +
                '<div class="setting-info">' +
                    '<span class="setting-title">' + esc(e.key) + '</span>' +
                    '<span class="setting-desc">' + esc(e.value || "") + '</span>' +
                    '<span class="setting-desc" style="margin-left:8px;opacity:.7;">[' + esc(botLabel(e.bot_id)) + ']</span>' +
                '</div>' +
                '<div style="display:flex;gap:8px;">' +
                    '<button type="button" class="btn btn-secondary btn-sm gb-memory-edit">' + esc(t("memory-edit", "Edit")) + '</button>' +
                    '<button type="button" class="btn btn-secondary btn-sm gb-memory-forget">' + esc(t("memory-forget", "Forget")) + '</button>' +
                '</div>' +
            '</div>';
        }).join("");
    }
    async function refresh() {
        ensureSwitch();
        setSyncStatus(t("memory-syncing", "Syncing…"));
        if (displayedOwner !== owner() || !isAuthenticated()) resetPanel();
        if (busy) return;
        var active = owner();
        var request = ++revision;
        var remote = await serverList();
        if (active !== owner() || request !== revision) return;
        if (remote) {
            loadFailed = false;
            entries = remote.entries.map(function (r) {
                return {
                    key: r.key,
                    value: String(r.value || "").substring(0, 2000),
                    bot_id: r.bot_id || null,
                    updated_at: r.updated_at || new Date().toISOString(),
                };
            });
            memoryEnabled = remote.enabled;
            setSyncStatus(t("memory-synced", "Synced"));
        } else {
            loadFailed = true;
            if (isAuthenticated()) setSyncStatus(t("status-offline", "Offline"));
            else setSyncStatus(t("memory-sync-signed-out", "Not signed in"));
        }
        paintSwitch();
        var search = document.getElementById("gbMemorySearch");
        if (search) query = search.value.trim();
        var scope = document.getElementById("gbMemoryScope");
        if (scope) scopeFilter = scope.value;
        renderList();
    }
    document.addEventListener("click", async function (e) {
        var active = owner();
        if (active !== displayedOwner) { resetPanel(); return; }
        if (busy || !isAuthenticated() || !document.getElementById("memory-section")?.contains(e.target)) return;
        if (e.target.id !== "gbMemoryClear" && !document.getElementById("gbMemoryList")?.contains(e.target)) return;
        var editBtn = e.target.closest && e.target.closest(".gb-memory-edit");
        if (editBtn) {
            var row = editBtn.closest("[data-memory-key]");
            editing = {
                key: row.getAttribute("data-memory-key"),
                botId: row.getAttribute("data-memory-bot") || null,
            };
            renderList();
            return;
        }
        var cancelBtn = e.target.closest && e.target.closest(".gb-memory-cancel");
        if (cancelBtn) {
            editing = null;
            renderList();
            return;
        }
        var saveBtn = e.target.closest && e.target.closest(".gb-memory-save");
        if (saveBtn) {
            var saveRow = saveBtn.closest("[data-memory-key]");
            var key = saveRow.getAttribute("data-memory-key");
            var oldBot = saveRow.getAttribute("data-memory-bot") || "";
            var valueEl = saveRow.querySelector(".gb-memory-edit-value");
            var scopeEl = saveRow.querySelector(".gb-memory-edit-scope");
            var value = valueEl ? valueEl.value.trim() : "";
            if (!value) return;
            var newBotId = null;
            if (!scopeEl || !editing || editing.key !== key || (editing.botId || "") !== oldBot) return;
            if (scopeEl.value === "bot") {
                newBotId = oldBot || window.__GB_SESSION__?.bot_id || window.ChatState?.currentBotId;
                if (!newBotId || newBotId === "default") {
                    setSyncStatus(t("error-save-failed", "Could not save changes."));
                    return;
                }
            }
            revision++;
            busy = true;
            setSyncStatus(t("memory-syncing", "Syncing…"));
            try {
                await serverPut(key, value.substring(0, 2000), newBotId, oldBot);
                if (active !== owner()) return;
                var idx = entries.findIndex(function (en) {
                    return en.key === key && String(en.bot_id || "") === String(oldBot || "");
                });
                if (idx !== -1) {
                    entries[idx].value = value.substring(0, 2000);
                    entries[idx].bot_id = newBotId;
                    entries[idx].updated_at = new Date().toISOString();
                }
                document.dispatchEvent(new CustomEvent("gb-memory-changed"));
                editing = null;
                setSyncStatus(t("memory-synced", "Synced"));
                renderList();
            } catch (err) {
                if (active !== owner()) return;
                setSyncStatus(t("error-save-failed", "Could not save changes."));
            } finally {
                if (active === owner()) busy = false;
            }
            return;
        }
        var forgetBtn = e.target.closest && e.target.closest(".gb-memory-forget");
        if (forgetBtn) {
            var fRow = forgetBtn.closest("[data-memory-key]");
            var fKey = fRow.getAttribute("data-memory-key");
            var fBot = fRow.getAttribute("data-memory-bot") || "";
            revision++;
            busy = true;
            setSyncStatus(t("memory-syncing", "Syncing…"));
            var fIdx = entries.findIndex(function (en) {
                return en.key === fKey && String(en.bot_id || "") === String(fBot || "");
            });
            try {
                if (fIdx === -1) throw new Error("unknown memory");
                await serverDelete(fKey, fBot);
                if (active !== owner()) return;
                entries.splice(fIdx, 1);
                document.dispatchEvent(new CustomEvent("gb-memory-changed"));
                setSyncStatus(t("memory-synced", "Synced"));
                renderList();
            } catch (err) {
                if (active !== owner()) return;
                setSyncStatus(t("status-offline", "Offline"));
            } finally {
                if (active === owner()) busy = false;
            }
            return;
        }
        if (e.target === document.getElementById("gbMemoryClear")) {
            var ok = await new Promise(function (resolve) {
                if (window.GBModal && typeof window.GBModal.confirm === "function") {
                    window.GBModal.confirm(
                        t("memory-clear-confirm", "Forget every remembered fact, on the server and in this browser?"),
                        t("modal-confirm-title", "Confirm"),
                        function () { resolve(true); },
                        function () { resolve(false); }
                    );
                    return;
                }
                resolve(false);
            });
            if (!ok || busy || active !== owner() || !e.target.isConnected) return;
            revision++;
            busy = true;
            setSyncStatus(t("memory-syncing", "Syncing…"));
            try {
                if (!isAuthenticated()) throw new Error("no session");
                var response = await fetch("/api/user/memory", {
                    method: "DELETE", headers: headers(), credentials: "same-origin",
                    mode: "same-origin", redirect: "error",
                });
                if (active !== owner()) return;
                if (!response.ok) throw new Error("clear failed");
                entries = [];
                document.dispatchEvent(new CustomEvent("gb-memory-changed"));
                renderList();
                setSyncStatus(t("memory-synced", "Synced"));
            } catch (err) {
                if (active !== owner()) return;
                setSyncStatus(t("status-offline", "Offline"));
            } finally {
                if (active === owner()) busy = false;
            }
        }
    });
    document.addEventListener("input", function (e) {
        if (e.target && e.target.id === "gbMemorySearch") {
            query = e.target.value.trim();
            renderList();
        }
    });
    document.addEventListener("change", function (e) {
        if (e.target && e.target.id === "gbMemoryScope") {
            scopeFilter = e.target.value;
            renderList();
        }
    });
    window.addEventListener("gb:session:cleared", resetPanel);
    window.addEventListener("gb:auth:logout", resetPanel);
    window.addEventListener("gb:auth:login", function () { resetPanel(); refresh(); });
    window.addEventListener("gb:session:ready", function (event) {
        if (!event.detail?.authenticated) resetPanel();
        else if (displayedOwner !== owner()) refresh();
    });
    document.addEventListener("DOMContentLoaded", refresh);
    document.addEventListener("gb-memory-synced", refresh);
    // The Memory section arrives with the integrations partial; if this module
    // ran before it, inject the switch as soon as the swap settles.
    document.addEventListener("htmx:afterSettle", function () {
        if (!document.getElementById("gbMemorySwitchCard")) ensureSwitch();
    });
    if (document.readyState !== "loading") refresh();
})();
