"use strict";
/**
 * 02_model_dock.js - assistant-style model button + grouped menu for classic chat.
 *
 * It never replaces chat's native <select id="modelPicker"> and never fetches
 * models itself: every entry is read from the options that chat's own
 * hydrateModelTiers / hydrateModelAccounts / hydrateModelAgents installed.
 * The select is kept in the DOM (visually hidden, keyboard operable) and a
 * real "change" event is dispatched after a pick so the classic persistence
 * still owns the preference.
 */
(function () {
    var P = window.GBChatAssistantParity = window.GBChatAssistantParity || {};
    var openMenu = null;
    var activeButton = null;
    /* Expansion remembered for this session, exactly like the assistant menu. */
    var openState = {};

    function t(key, fallback) {
        return typeof window.gbT === "function" ? window.gbT(key, fallback) : fallback;
    }
    function esc(value) {
        return String(value == null ? "" : value).replace(/&/g, "&amp;")
            .replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
    }
    function caret() {
        return '<svg class="gb-parity-model-group-caret" width="10" height="10" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5" aria-hidden="true"><polyline points="6 9 12 15 18 9"/></svg>';
    }
    function logoMark(svg) {
        return svg ? '<span class="gb-parity-model-group-logo">' + svg + '</span>' : "";
    }
    function nodeOf(html) {
        var box = document.createElement("span");
        box.innerHTML = html;
        return box.firstChild;
    }

    /* Shared provider marks live in chat-model-tag.js (loaded first), so the
     * answer tag, status line and this dock all show the same logo. */
    var logoFor = P.logoFor;
    var ICONS = P.ICONS;
    function parseValue(value) {
        var v = String(value || "");
        if (v.indexOf("acct:") === 0) {
            var rest = v.slice(5);
            var slash = rest.indexOf("/");
            return { kind: "account", provider: slash > 0 ? rest.slice(0, slash) : rest };
        }
        if (v.indexOf("sub:") === 0) return { kind: "agent", provider: v.slice(4) };
        if (v.indexOf("local:") === 0 || v === "free") return { kind: "local", provider: "" };
        return { kind: "tier", provider: "" };
    }

    /* Data comes only from options chat's own hydration installed. The engine
     * in use is repeated on top; every row carries data-value for focus restore. */
    function collectGroups(select) {
        var tiers = [], accounts = {}, names = [], agents = [], local = [];
        var selected = select.value;
        for (var i = 0; i < select.options.length; i++) {
            var opt = select.options[i];
            var parent = opt.parentNode;
            var isAgentOpt = parent && parent.tagName === "OPTGROUP" &&
                String(parent.className).indexOf("gb-model-agent-group") >= 0;
            var isAccountOpt = parent && parent.tagName === "OPTGROUP" &&
                String(parent.className).indexOf("gb-model-account-group") >= 0;
            var info = parseValue(opt.value);
            var label = String(opt.textContent || opt.value).trim();
            var entry = {
                value: opt.value,
                label: label,
                logo: logoFor(isAgentOpt ? (info.provider || opt.value) : info.provider, label),
                disabled: !!opt.disabled,
                active: opt.value === selected
            };
            if (!entry.label) continue;
            if (isAgentOpt || info.kind === "agent") {
                agents.push(entry);
            } else if (isAccountOpt || info.kind === "account") {
                var name = (parent && parent.label) || info.provider ||
                    t("chat-parity-model-accounts", "Provider accounts");
                if (!accounts[name]) {
                    accounts[name] = { name: name, logo: logoFor(info.provider || name), items: [] };
                    names.push(name);
                }
                accounts[name].items.push(entry);
            } else if (info.kind === "local") {
                entry.logo = logoFor(opt.value, label, true);
                local.push(entry);
            } else {
                entry.logo = logoFor(opt.value, label);
                tiers.push(entry);
            }
        }
        var selOpt = select.options[select.selectedIndex];
        var current = null;
        if (selOpt) {
            var selectedInfo = parseValue(selOpt.value);
            var selectedLabel = String(selOpt.textContent || selOpt.value).trim();
            current = {
                value: "__current__", realValue: selOpt.value,
                label: selectedLabel,
                logo: logoFor(selectedInfo.provider || selOpt.value, selectedLabel, true),
                active: true,
                disabled: !!selOpt.disabled
            };
        }
        return { current: current, tiers: tiers, agents: agents, accounts: accounts,
            accountNames: names, local: local };
    }

    function makeItem(entry, select, isCurrent) {
        var item = document.createElement("button");
        item.type = "button";
        item.className = "gb-parity-model-menu-item" + (entry.active ? " active" : "") +
            (isCurrent ? " is-current" : "");
        item.setAttribute("data-value", entry.value);
        item.setAttribute("role", "menuitemradio");
        item.setAttribute("aria-checked", entry.active ? "true" : "false");
        item.setAttribute("tabindex", "-1");
        if (entry.disabled) item.disabled = true;
        item.innerHTML = logoMark(entry.logo) +
            '<span class="gb-parity-model-menu-name">' + esc(entry.label) + '</span>' +
            (isCurrent ? '<span class="gb-parity-model-menu-tag">' +
                esc(t("chat-parity-in-use", "In use")) + '</span>' : "");
        item.addEventListener("click", function (e) {
            e.stopPropagation();
            choose(select, isCurrent ? entry.realValue : entry.value);
        });
        return item;
    }

    function makeGroup(id, name, logo, children, defaultOpen, cls) {
        var open = Object.prototype.hasOwnProperty.call(openState, id) ? openState[id] : defaultOpen;
        var wrap = document.createElement("div");
        wrap.className = "gb-parity-model-group" + (cls ? " " + cls : "") + (open ? " open" : "");
        wrap.setAttribute("data-group", id);
        var head = document.createElement("button");
        head.type = "button";
        head.className = "gb-parity-model-group-head";
        head.setAttribute("data-group-head", id);
        head.setAttribute("role", "menuitem");
        head.setAttribute("aria-expanded", open ? "true" : "false");
        head.setAttribute("tabindex", "-1");
        head.innerHTML = logoMark(logo) +
            '<span class="gb-parity-model-group-name">' + esc(name) + '</span>' +
            '<span class="gb-parity-model-group-count">' + children.length + '</span>' + caret();
        head.addEventListener("click", function (e) {
            e.stopPropagation();
            var now = wrap.classList.toggle("open");
            openState[id] = now;
            head.setAttribute("aria-expanded", now ? "true" : "false");
        });
        var list = document.createElement("div");
        list.className = "gb-parity-model-group-list";
        children.forEach(function (child) { if (child) list.appendChild(child); });
        wrap.appendChild(head);
        wrap.appendChild(list);
        return wrap;
    }

    function buildMenu(select, data) {
        var menu = document.createElement("div");
        menu.className = "gb-parity-model-menu";
        menu.setAttribute("role", "menu");
        menu.setAttribute("aria-label", t("tour-chat-model-title", "Choose the model"));

        var head = document.createElement("div");
        head.className = "gb-parity-model-menu-head";
        var title = document.createElement("span");
        title.textContent = t("tour-chat-model-title", "Choose the model");
        var close = document.createElement("button");
        close.type = "button";
        close.className = "gb-parity-model-menu-close";
        close.setAttribute("aria-label", t("action-close", "Close"));
        close.addEventListener("click", function (e) { e.stopPropagation(); closeMenu(); });
        head.appendChild(title);
        head.appendChild(close);
        menu.appendChild(head);

        if (data.current) menu.appendChild(makeItem(data.current, select, true));
        if (data.tiers.length) {
            menu.appendChild(makeGroup("tiers", t("chat-parity-model-tiers", "Auto & tiers"), "",
                data.tiers.map(function (it) { return makeItem(it, select); }), true));
        }
        if (data.agents.length) {
            menu.appendChild(makeGroup("agents", t("eng-group-acp", "Subscriptions"), ICONS.plan,
                data.agents.map(function (it) { return makeItem(it, select); }),
                data.agents.some(function (it) { return it.active; })));
        }
        if (data.accountNames.length) {
            var nested = data.accountNames.map(function (name) {
                var acc = data.accounts[name];
                return makeGroup("acct-" + name, name, acc.logo,
                    acc.items.map(function (it) { return makeItem(it, select); }),
                    acc.items.some(function (it) { return it.active; }) || data.accountNames.length <= 2,
                    "gb-parity-model-group-sub");
            });
            menu.appendChild(makeGroup("accounts", t("eng-group-own-key", "Own keys"),
                ICONS.key, nested, true));
        }
        if (data.local.length) {
            menu.appendChild(makeGroup("local", t("eng-group-local", "Local models"), ICONS.local,
                data.local.map(function (it) { return makeItem(it, select); }),
                data.local.some(function (it) { return it.active; })));
        }

        var foot = document.createElement("button");
        foot.type = "button";
        foot.className = "gb-parity-model-menu-action gb-parity-model-menu-foot";
        foot.setAttribute("data-value", "__settings__");
        foot.setAttribute("role", "menuitem");
        foot.setAttribute("tabindex", "-1");
        foot.innerHTML = logoMark(ICONS.gear) + '<span>' +
            esc(t("nav-settings", "Settings") + " \u203A " + t("mdl-title", "Model")) + '</span>';
        foot.addEventListener("click", function (e) { e.stopPropagation(); openSettings(); });
        menu.appendChild(foot);

        rove(menu, menu.querySelector(".is-current") || visibleItems(menu)[0] || null);
        return menu;
    }

    /** Settings > Model, from the menu footer (same path as the free reminder). */
    function openSettings() {
        closeMenu();
        if (window.openApp) window.openApp("settings");
        else window.location.hash = "#settings";
        setTimeout(function () {
            if (typeof window.GBSettingsActivateSection === "function") {
                window.GBSettingsActivateSection("model");
                return;
            }
            var nav = document.querySelector('a.nav-item[href="#model"], [data-section="model"]');
            if (nav && typeof nav.click === "function") nav.click();
        }, 250);
    }

    /* Re-read the sources chat already uses. Option changes are observed below,
     * so an async hydration redraws an open menu without losing keyboard focus. */
    function refreshSources() {
        if (typeof window.hydrateModelTiers === "function") window.hydrateModelTiers();
        if (typeof window.hydrateModelAccounts === "function") window.hydrateModelAccounts();
        if (typeof window.hydrateModelAgents === "function") window.hydrateModelAgents();
        if (typeof window.hydrateModelLocal === "function") window.hydrateModelLocal();
    }

    function visibleItems(menu) {
        var all = menu.querySelectorAll(
            ".gb-parity-model-group-head, .gb-parity-model-menu-item, .gb-parity-model-menu-foot");
        var out = [];
        for (var i = 0; i < all.length; i++) {
            var el = all[i];
            if (el.disabled) continue;
            if (el.closest(".gb-parity-model-group:not(.open) > .gb-parity-model-group-list")) continue;
            out.push(el);
        }
        return out;
    }

    function rove(menu, target) {
        var all = menu.querySelectorAll(
            ".gb-parity-model-group-head, .gb-parity-model-menu-item, .gb-parity-model-menu-foot");
        for (var i = 0; i < all.length; i++) {
            all[i].setAttribute("tabindex", all[i] === target ? "0" : "-1");
        }
        if (target && typeof target.focus === "function") target.focus();
    }

    function focusKey(node) {
        if (!node) return null;
        if (node.hasAttribute("data-value")) {
            return '[data-value="' + node.getAttribute("data-value").replace(/"/g, '\\"') + '"]';
        }
        if (node.hasAttribute("data-group-head")) {
            return '[data-group-head="' + node.getAttribute("data-group-head").replace(/"/g, '\\"') + '"]';
        }
        return null;
    }

    function fireChange(select) {
        var event;
        try {
            if (typeof Event === "function") event = new Event("change", { bubbles: true });
            else {
                event = document.createEvent("Event");
                event.initEvent("change", true, true);
            }
            select.dispatchEvent(event);
        } catch (e) {
            /* the value is already applied; classic chat owns persistence */
        }
    }

    function choose(select, value) {
        var target = null;
        for (var i = 0; i < select.options.length; i++) {
            if (select.options[i].value === value) { target = select.options[i]; break; }
        }
        if (!target || target.disabled) return;
        select.value = value;
        closeMenu();
        fireChange(select);
    }

    function onDocClick(event) {
        if (!openMenu || !activeButton) return;
        if (activeButton.contains(event.target) || openMenu.contains(event.target)) return;
        closeMenu();
    }

    function onKeyDown(event) {
        if (!openMenu) return;
        var key = event.key;
        if (key === "Escape" || event.keyCode === 27) { closeMenu(); return; }
        var items = visibleItems(openMenu);
        if (!items.length) return;
        var at = items.indexOf(document.activeElement);
        var next = -1;
        var handled = true;
        if (key === "ArrowDown" || event.keyCode === 40) {
            next = at < 0 ? 0 : (at + 1) % items.length;
        } else if (key === "ArrowUp" || event.keyCode === 38) {
            next = at < 0 ? items.length - 1 : (at - 1 + items.length) % items.length;
        } else if (key === "Home") {
            next = 0;
        } else if (key === "End") {
            next = items.length - 1;
        } else if (key === "ArrowRight") {
            if (at >= 0 && items[at].classList.contains("gb-parity-model-group-head") &&
                items[at].getAttribute("aria-expanded") === "false") items[at].click();
        } else if (key === "ArrowLeft") {
            if (at >= 0 && items[at].classList.contains("gb-parity-model-group-head")) {
                if (items[at].getAttribute("aria-expanded") === "true") items[at].click();
            } else if (at >= 0) {
                var group = items[at].closest(".gb-parity-model-group");
                var head = group && group.querySelector(":scope > .gb-parity-model-group-head");
                if (head) rove(openMenu, head);
            }
        } else if (key === "Enter" || key === " " || event.keyCode === 13 || event.keyCode === 32) {
            if (at >= 0 && typeof items[at].click === "function") items[at].click();
        } else {
            handled = false;
        }
        if (next >= 0) rove(openMenu, items[next]);
        if (handled) {
            event.preventDefault();
            event.stopPropagation();
        }
    }

    function closeMenu() {
        if (openMenu && openMenu.parentNode) openMenu.parentNode.removeChild(openMenu);
        openMenu = null;
        if (activeButton) activeButton.setAttribute("aria-expanded", "false");
        activeButton = null;
        document.removeEventListener("click", onDocClick, false);
        document.removeEventListener("keydown", onKeyDown, false);
    }

    function toggle(select, button) {
        if (openMenu && activeButton === button) { closeMenu(); return; }
        closeMenu();
        refreshSources();
        var menu = buildMenu(select, collectGroups(select));
        button.appendChild(menu);
        button.setAttribute("aria-expanded", "true");
        openMenu = menu;
        activeButton = button;
        /* buildMenu rove ran while detached; focus again now it is in the DOM. */
        rove(menu, menu.querySelector(".is-current") || visibleItems(menu)[0] || null);
        document.addEventListener("click", onDocClick, false);
        document.addEventListener("keydown", onKeyDown, false);
    }

    function refresh(select, button) {
        if (!select || !button || !select.parentNode) return;
        var opt = select.options[select.selectedIndex];
        var label = button.querySelector(".gb-parity-model-btn-label");
        var text = opt ? String(opt.textContent || opt.value).trim() :
            t("tour-chat-model-title", "Choose the model");
        if (label) label.textContent = text;
        button.title = text;
        button.setAttribute("aria-label", t("tour-chat-model-title", "Choose the model") + ": " + text);
        var info = opt ? parseValue(opt.value) : { kind: "tier", provider: "" };
        var mark = logoMark(logoFor(info.provider || (opt ? opt.value : ""), text, true));
        /* Direct child only: an open menu also carries group-logo spans. */
        var first = button.firstElementChild;
        var old = first && String(first.className).indexOf("gb-parity-model-group-logo") >= 0
            ? first : null;
        if (old && old.parentNode) old.parentNode.removeChild(old);
        if (mark) {
            var node = nodeOf(mark);
            if (node && label && label.parentNode) label.parentNode.insertBefore(node, label);
        }
        if (openMenu && activeButton === button && openMenu.parentNode) {
            var key = focusKey(openMenu.contains(document.activeElement) ? document.activeElement : null);
            var fresh = buildMenu(select, collectGroups(select));
            openMenu.parentNode.replaceChild(fresh, openMenu);
            openMenu = fresh;
            if (key) {
                var target = fresh.querySelector(key);
                if (target) rove(fresh, target);
            }
        }
    }

    function mount() {
        var select = document.getElementById("modelPicker");
        if (!select || !select.parentNode) return P;
        if (select.getAttribute("data-gb-parity-model-dock")) return P;
        select.setAttribute("data-gb-parity-model-dock", "1");

        var parent = select.parentNode;
        var dock = document.createElement("div");
        dock.className = "gb-parity-model-dock";
        parent.insertBefore(dock, select);
        dock.appendChild(select);
        select.classList.add("gb-parity-native-select-hidden");

        var button = document.createElement("button");
        button.type = "button";
        button.className = "gb-parity-model-btn";
        button.setAttribute("aria-haspopup", "menu");
        button.setAttribute("aria-expanded", "false");
        button.innerHTML = '<span class="gb-parity-model-btn-label"></span>' + caret();
        dock.appendChild(button);

        button.addEventListener("click", function (e) { e.stopPropagation(); toggle(select, button); });
        select.addEventListener("keydown", function (e) {
            if (e.key === "Enter" || e.key === " " || e.keyCode === 13 || e.keyCode === 32) {
                e.preventDefault();
                toggle(select, button);
            }
        });
        select.addEventListener("change", function () { refresh(select, button); });
        window.addEventListener("gb:auth:login", function () { refresh(select, button); });

        /* chat hydrates tiers/accounts/agents asynchronously without firing
         * change: observe option additions so the list stays in sync without
         * fetching anything ourselves. */
        if (typeof MutationObserver === "function") {
            var observer = new MutationObserver(function () { refresh(select, button); });
            observer.observe(select, { childList: true, subtree: true, characterData: true });
        }
        refresh(select, button);
        return P;
    }

    P.modelDock = { mount: mount };
})();
