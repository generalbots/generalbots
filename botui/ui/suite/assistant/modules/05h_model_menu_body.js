"use strict";
/**
 * 05h_model_menu_body.js - What the engine menu ("// Motores") lists.
 *
 * 05b_model_picker.js opens and closes the menu and switches the engine;
 * this module draws it: the engine in use first, then Assinaturas (one
 * sub-group per linked agent: its default and its models), Chaves próprias (one sub-group per provider account
 * with the models switched on in Settings > Modelo, tagged API), Modelos
 * locais (installed models with their size), the free model, and the footer
 * to Settings > Modelo. It draws at once from what is known and again once
 * the accounts, agents and local models are read.
 */
(function () {
    var A = window.GBAssistant;
    function tr(pt, en) { return (A.locale || "").startsWith("pt") ? pt : en; }
    function esc(s) { return String(s == null ? "" : s).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;"); }
    function icon(name) { return A.engineIcon ? A.engineIcon(name) : ""; }
    function logo(value, fallback) { return A.engineLogo ? A.engineLogo(value, "", fallback) : ""; }
    function el(tag, cls, html) {
        var n = document.createElement(tag);
        if (cls) { n.className = cls; }
        if (html) { n.innerHTML = html; }
        return n;
    }

    /* Which groups the person opened or closed stays for this session. */
    var openState = {};

    function current() { return A.selectedModel || A.defaultModel || ""; }
    function destination() { return A.destination || A.engineEndpoint || {}; }
    function hostOf(url) { try { return new URL(url).hostname; } catch (e) { return ""; } }

    /** "externo · api.example.com", "local · neste computador", "assinatura · Anthropic". */
    function whereLabel(value) {
        var v = String(value || "");
        if (/^sub:/.test(v)) {
            var meta = A._agentMeta ? A._agentMeta(v.slice(4).split("/")[0]) : null;
            return tr("assinatura", "subscription") + (meta ? " · " + meta.co : "");
        }
        var acct = /^acct:([^/]+)\//.exec(v);
        if (acct) {
            var hit = (A.accounts || []).filter(function (a) { return a.id === acct[1]; })[0] || {};
            return tr("externo", "external") + " · " + (hit.host || hostOf(hit.url) || hit.name || acct[1]);
        }
        var dest = destination();
        if (dest.scope === "machine") { return tr("local · neste computador", "local · on this computer"); }
        if (dest.scope === "network") { return tr("rede", "network") + (dest.host ? " · " + dest.host : ""); }
        if (dest.scope === "external" || A.engineMode === "free") { return tr("externo", "external") + (dest.host ? " · " + dest.host : ""); }
        return "";
    }

    function sizeLabel(bytes) {
        if (!bytes) { return ""; }
        var gb = bytes / 1e9;
        var txt = gb >= 10 ? Math.round(gb).toString() : gb.toFixed(1);
        return ((A.locale || "").startsWith("pt") ? txt.replace(".", ",") : txt) + " GB";
    }

    /* ---- Rows ---- */
    function row(item, ctx) {
        var b = el("button", "gb-model-menu-item gb-mm-row" + (item.active ? " active" : ""));
        b.type = "button";
        b.setAttribute("data-value", item.key || item.value || "");
        b.innerHTML = (item.logo ? item.logo : "") +
            '<span class="gb-model-menu-name">' + esc(item.name) + '</span>' +
            (item.meta ? '<span class="gb-model-menu-meta">' + esc(item.meta) + '</span>' : "") +
            (item.tag ? '<span class="gb-mm-tag">' + esc(item.tag) + '</span>' : "");
        b.title = item.title || item.name;
        b.addEventListener("click", function (e) { e.stopPropagation(); item.pick(ctx); });
        return b;
    }

    function group(id, name, mark, count, children, defaultOpen, cls) {
        var open = openState[id] !== undefined ? openState[id] : defaultOpen;
        var g = el("div", "gb-model-group gb-mm-group" + (cls ? " " + cls : "") + (open ? " open" : ""));
        g.setAttribute("data-group", id);
        var head = el("button", "gb-model-group-head",
            '<span class="gb-mm-mark">' + mark + '</span>' +
            '<span class="gb-model-group-name">' + esc(name) + '</span>' +
            '<span class="gb-model-group-count">' + count + '</span>' +
            '<span class="gb-model-group-caret">' + icon("chevron") + '</span>');
        head.type = "button";
        head.setAttribute("aria-expanded", String(open));
        head.addEventListener("click", function (e) {
            e.stopPropagation();
            var now = g.classList.toggle("open");
            openState[id] = now;
            head.setAttribute("aria-expanded", String(now));
        });
        var list = el("div", "gb-model-group-list");
        children.forEach(function (c) { list.appendChild(c); });
        g.append(head, list);
        return g;
    }

    /* ---- Data ---- */
    /* One group per linked agent: its own default ("sub:<provider>") and the
       models switched on in Settings > Modelo ("sub:<provider>/<model>"). */
    function subscriptionGroups(ctx) {
        var groups = (A.linkedAgents || []).map(function (x) {
            var base = "sub:" + x.id;
            var sub = (A.subscriptions || []).filter(function (s) { return s.provider === x.id; })[0] || {};
            var items = [{ value: base, name: A.agentModelLabel({ id: "default" }) }].concat((sub.models || [])
                .filter(function (m) { return m.id && m.id !== "default"; })
                .map(function (m) { return { value: base + "/" + m.id, name: A.agentModelLabel(m) }; }));
            items.forEach(function (it) {
                it.tag = tr("PLANO", "PLAN");
                it.active = A.selectedModel === it.value || (it.value === base && A.selectedModel === base + "/default");
                it.pick = function (c) {
                    if (typeof A.setAgentEnabled === "function") { A.setAgentEnabled(true); }
                    c.pick(it.value);
                };
            });
            return { id: x.id, name: x.name, mark: logo(base, "plan"), items: items };
        });
        var total = groups.reduce(function (n, g) { return n + g.items.length; }, 0);
        return groups.map(function (g) {
            var holds = g.items.some(function (it) { return it.active; });
            g.node = group("sub-" + g.id, g.name, g.mark, g.items.length,
                g.items.map(function (it) { return row(it, ctx); }), holds || total <= 6, "gb-mm-sub");
            g.holds = holds;
            return g;
        });
    }

    /* The models switched on for each agent, read again when the menu opens. */
    function refreshSubscriptions() {
        return A.apiFetch("/api/chat/models?bot=" + encodeURIComponent(A.botName || "default"))
            .then(function (r) { return r.ok ? r.json() : null; })
            .then(function (d) { if (d && Array.isArray(d.subscriptions)) { A.subscriptions = d.subscriptions; } });
    }

    function accountGroups(ctx) {
        var accounts = (A.accounts || []).filter(function (acc) { return (acc.models || []).length; });
        var total = accounts.reduce(function (n, acc) { return n + acc.models.length; }, 0);
        return accounts.map(function (acc) {
            var rows = acc.models.map(function (m) {
                return row({ value: m.value, name: m.model, tag: "API", active: A.selectedModel === m.value,
                    pick: function (c) { c.pick(m.value); } }, ctx);
            });
            var holds = acc.models.some(function (m) { return m.value === A.selectedModel; });
            var mark = logo("acct:" + acc.id + "/", "key");
            return group("acct-" + acc.id, acc.name || acc.id, mark, acc.models.length, rows, holds || total <= 6, "gb-mm-sub");
        });
    }

    function localItems(data) {
        var cur = A.fullModelName(A.defaultModel || "");
        var inUse = !A.selectedModel || A.selectedModel === A.defaultModel;
        var out = [];
        ((data && data.tiers) || []).forEach(function (tier) {
            (tier.models || []).forEach(function (m) {
                if (!m.downloaded) { return; }
                var isCur = m.file === cur;
                out.push({ key: "local:" + m.id, name: m.name, meta: sizeLabel(m.size_bytes), active: isCur && inUse,
                    pick: function (ctx) { if (isCur) { ctx.pick(A.defaultModel); } else { ctx.switchTo({ local: m.id }); } } });
            });
        });
        return out;
    }

    function tierItems() {
        var seen = {}, out = [];
        if (A.defaultModel) { seen[A.defaultModel] = true; }
        (A.tiers || []).forEach(function (t) {
            if (seen[t.model] || t.inherits_default) { return; }
            seen[t.model] = true;
            out.push({ value: t.model, name: A.shortModelName(t.model), logo: logo(t.model), active: A.selectedModel === t.model,
                pick: function (ctx) { ctx.pick(t.model); } });
        });
        return out;
    }

    /* ---- Build ---- */
    function body(ctx) {
        var box = el("div", "gb-mm-body");
        var count = 0;
        var cur = current();
        if (cur) {
            var top = row({ key: "current", name: A.shortModelName(cur), meta: whereLabel(cur), logo: logo(cur),
                tag: tr("EM USO", "IN USE"), active: true, title: A.fullModelName(cur),
                pick: function (c) { c.pick(cur); } }, ctx);
            top.classList.add("gb-model-menu-current", "gb-mm-current");
            box.appendChild(top);
            count++;
        }
        tierItems().forEach(function (it) { box.appendChild(row(it, ctx)); count++; });

        var subs = subscriptionGroups(ctx);
        if (subs.length) {
            var subRows = subs.map(function (g) { return g.node; });
            var runtimeOff = typeof A.agentRuntimeReady === "function" && !A.agentRuntimeReady();
            if (runtimeOff && typeof A.openAgentRuntimeSettings === "function") {
                var link = el("button", "gb-model-menu-action gb-mm-note", "<span>" + esc(tr("Requer Modo Agente", "Requires Agent Mode")) + "</span>");
                link.type = "button";
                link.addEventListener("click", function (e) { e.stopPropagation(); ctx.close(); A.openAgentRuntimeSettings(); });
                subRows.push(link);
            }
            box.appendChild(group("agents", tr("Assinaturas", "Subscriptions"), icon("plan"), subs.length, subRows,
                subs.some(function (g) { return g.holds; })));
            count += subs.reduce(function (n, g) { return n + g.items.length; }, 0);
        }

        var accts = accountGroups(ctx);
        if (accts.length) {
            var apiCount = (A.accounts || []).reduce(function (n, a) { return n + ((a.models || []).length); }, 0);
            box.appendChild(group("accounts", A.engineName("own_key", "group"), icon("key"), accts.length, accts, true));
            count += apiCount;
        }

        var locals = localItems(A._localModels);
        if (locals.length) {
            box.appendChild(group("local", A.engineName("local", "group"), icon("local"), locals.length,
                locals.map(function (it) { return row(it, ctx); }), true));
            count += locals.length;
        }

        if (A.engineMode && A.engineMode !== "free") {
            box.appendChild(row({ key: "free", name: A.engineName("free", "group"), meta: tr("Kilo (NVIDIA) · EUA", "Kilo (NVIDIA) · US"),
                logo: A.engineLogo("nvidia", "", "free"),
                pick: function (c) { c.switchTo({ mode: "free" }); } }, ctx));
            count++;
        }
        return { node: box, count: count };
    }

    function headCount(n) {
        return n + " " + (n === 1 ? tr("DISPONÍVEL", "AVAILABLE") : tr("DISPONÍVEIS", "AVAILABLE"));
    }

    /** Where the focus was, so a redraw puts it back on the same entry. */
    function focusKey(node) {
        if (!node) { return null; }
        if (node.hasAttribute("data-value")) { return '[data-value="' + node.getAttribute("data-value").replace(/"/g, '\\"') + '"]'; }
        var g = node.closest("[data-group]");
        if (g && node.classList.contains("gb-model-group-head")) { return '[data-group="' + g.getAttribute("data-group") + '"] > .gb-model-group-head'; }
        return node.classList.contains("gb-mm-foot") ? ".gb-mm-foot" : null;
    }

    /** Draws the menu into `menu`; `ctx` = {pick, switchTo, close, isOpen}. */
    A.buildEngineMenu = function (menu, ctx) {
        menu.classList.add("gb-mm");
        menu.setAttribute("aria-label", tr("Motores", "Engines"));
        var head = el("div", "gb-engine-label gb-model-menu-title gb-mm-head");
        head.appendChild(el("span", "gb-mm-title", esc(tr("Motores", "Engines"))));
        var countEl = el("span", "gb-mm-count");
        head.appendChild(countEl);
        var built = body(ctx);
        countEl.textContent = headCount(built.count);
        var foot = el("button", "gb-model-menu-action gb-mm-foot",
            '<span class="gb-mm-foot-ico">' + icon("gear") + '</span><span>' + esc(tr("Trocar modelo…", "Switch model…")) + '</span>' +
            '<span class="gb-mm-foot-hint">' + esc(tr("Oficina", "Workshop")) + '</span>');
        foot.type = "button";
        foot.addEventListener("click", function (e) { e.stopPropagation(); ctx.close(); A.openModelSettings(); });
        menu.append(head, built.node, foot);

        /* Read what may have changed since the page opened, then draw again. */
        var reads = [
            A.refreshAccounts ? A.refreshAccounts() : null,
            A.loadLinkedAgents ? A.loadLinkedAgents() : null,
            refreshSubscriptions(),
            A.apiFetch("/api/llm/local/models").then(function (r) { return r.ok ? r.json() : null; })
                .then(function (d) { if (d) { A._localModels = d; } }).catch(function () { /* keeps what it has */ })
        ];
        Promise.all(reads.map(function (p) { return Promise.resolve(p).catch(function () { return null; }); })).then(function () {
            if (!ctx.isOpen()) { return; }
            var key = focusKey(menu.contains(document.activeElement) ? document.activeElement : null);
            var again = body(ctx);
            menu.replaceChild(again.node, menu.querySelector(".gb-mm-body"));
            countEl.textContent = headCount(again.count);
            A.fitEngineMenu(menu);
            if (typeof A.modelMenuRefresh === "function") { A.modelMenuRefresh(menu, key); }
        });
    };

    /** Keeps the open menu inside the window. It always opens upward, above
     *  the engine panel; when the room above is short its height is capped
     *  and the list scrolls inside. */
    A.fitEngineMenu = function (menu) {
        var anchor = menu.previousElementSibling;
        if (!anchor || !menu.isConnected) { return; }
        menu.style.maxHeight = "";
        var zoom = parseFloat(getComputedStyle(document.documentElement).getPropertyValue("--gb-zoom")) || 1;
        var top = 8;
        for (var p = menu.parentElement; p && p !== document.body; p = p.parentElement) {
            var style = getComputedStyle(p);
            if (style.overflowY !== "visible" || style.overflowX !== "visible") {
                top = Math.max(top, p.getBoundingClientRect().top + 8);
            }
        }
        var box = menu.getBoundingClientRect();
        if (box.top >= top) { return; }
        menu.style.maxHeight = Math.max(120, Math.floor((box.bottom - top) / zoom)) + "px";
    };

    /** Settings > Modelo, from the menu footer. */
    A.openModelSettings = function () {
        A.switchView("settings");
        setTimeout(function () {
            var tab = document.querySelector('.gb-set-tab[data-section="model"]');
            if (tab) { tab.click(); }
        }, 80);
    };
})();
