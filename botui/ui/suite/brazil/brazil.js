"use strict";
(function() {
    var root = document.currentScript?.closest(".gb-brazil-app") || document.querySelector(".gb-brazil-app");
    if (!root) return;
    function getTabs() {
        return Array.prototype.slice.call(root.querySelectorAll('#tax-tabs [data-tab-trigger]'));
    }
    function activateTab(btn) {
        var tabs = getTabs();
        tabs.forEach(function(b) {
            var isActive = b === btn;
            b.classList.toggle("active", isActive);
            b.setAttribute("aria-selected", isActive ? "true" : "false");
            b.tabIndex = isActive ? 0 : -1;
        });
        var panel = btn.getAttribute("data-panel");
        var main = root.querySelector("#gb-brazil-content");
        var validators = root.querySelector("#gb-validators");
        if (panel === "validators") {
            if (main) main.hidden = true;
            if (validators) {
                validators.hidden = false;
                validators.setAttribute("aria-labelledby", btn.id || "tax-tabs");
            }
        } else {
            if (main) {
                main.hidden = false;
                if (btn.id) main.setAttribute("aria-labelledby", btn.id);
            }
            if (validators) validators.hidden = true;
        }
        var strip = btn.parentElement;
        var item = btn.getBoundingClientRect();
        var bounds = strip.getBoundingClientRect();
        if (item.left < bounds.left) strip.scrollLeft += item.left - bounds.left - 3;
        else if (item.right > bounds.right) strip.scrollLeft += item.right - bounds.right + 3;
    }
    root.addEventListener("click", function(e) {
        var t = e.target.closest("#tax-tabs [data-tab-trigger]");
        if (t) activateTab(t);
    });
    root.addEventListener("keydown", function(e) {
        var current = e.target.closest("#tax-tabs [data-tab-trigger]");
        if (!current) return;
        var tabs = getTabs();
        var idx = tabs.indexOf(current);
        if (idx === -1) return;
        var next = null;
        if (e.key === "ArrowRight") next = tabs[(idx + 1) % tabs.length];
        else if (e.key === "ArrowLeft") next = tabs[(idx - 1 + tabs.length) % tabs.length];
        else if (e.key === "Home") next = tabs[0];
        else if (e.key === "End") next = tabs[tabs.length - 1];
        if (next) {
            e.preventDefault();
            next.click();
            next.focus({ preventScroll: true });
        }
    });

    // #3363 — fragment fetches that fail used to leave the previous tab body
    // (or the initial "Loading…") on screen with no explanation. Name the
    // failure in the content region and offer a retry that re-issues the
    // active tab's request.
    function tr(key, fallback) {
        return typeof window.gbT === "function" ? window.gbT(key, fallback) : fallback;
    }

    function activeTabHx() {
        var active = getTabs().filter(function (b) { return b.classList.contains("active"); })[0];
        return active ? active.getAttribute("hx-get") : "/suite/brazil/fragments/dashboard";
    }

    function staleRequest(detail) {
        var path = detail?.requestConfig?.path;
        return path && path.startsWith("/suite/brazil/fragments/") && path !== activeTabHx();
    }

    root.addEventListener("htmx:beforeSwap", function (event) {
        var detail = event.detail;
        if (detail?.target?.id === "gb-brazil-content" && staleRequest(detail)) {
            detail.shouldSwap = false;
        }
    });

    function showServiceError() {
        var main = root.querySelector("#gb-brazil-content");
        if (!main) return;
        disposeHistory?.();
        main.innerHTML = "";
        var box = document.createElement("div");
        box.className = "gb-empty";
        box.setAttribute("role", "status");
        box.setAttribute("aria-live", "polite");
        var text = document.createElement("p");
        text.textContent = tr("brazil-service-unavailable", "The tax service did not answer. Nothing was submitted.");
        var retry = document.createElement("button");
        retry.type = "button";
        retry.className = "gb-btn gb-btn-primary";
        retry.textContent = tr("action-retry", "Try again");
        retry.addEventListener("click", function () {
            var url = activeTabHx();
            if (window.htmx && typeof window.htmx.ajax === "function") {
                window.htmx.ajax("GET", url, { target: "#gb-brazil-content", swap: "innerHTML" });
            }
        });
        box.appendChild(text);
        box.appendChild(retry);
        main.appendChild(box);
    }

    root.addEventListener("htmx:responseError", function (event) {
        var target = event.detail && event.detail.target;
        if (target && target.id === "gb-brazil-content" && !staleRequest(event.detail)) showServiceError();
    });
    root.addEventListener("htmx:sendError", function (event) {
        var target = event.detail && event.detail.target;
        if (target && target.id === "gb-brazil-content" && !staleRequest(event.detail)) showServiceError();
    });


    const pageSize = 25;

    function localDay(time) {
        const d = new Date(time);
        return [d.getFullYear(), String(d.getMonth() + 1).padStart(2, "0"),
            String(d.getDate()).padStart(2, "0")].join("-");
    }

    async function documents(type, signal) {
        const response = await fetch("/api/tax/" + type.toLowerCase(), {
            credentials: "same-origin",
            headers: window.GBSecurity?.buildAuthHeaders?.({}) || {},
            cache: "no-store",
            redirect: "error",
            signal
        });
        if (!response.ok) throw new Error(String(response.status));
        const rows = await response.json();
        return rows.map(item => {
            const time = Date.parse(item.created_at);
            const ids = [item.emitter_cnpj || item.provider_cnpj || item.sender_cnpj, item.recipient_cnpj].filter(Boolean);
            return {
                type, time, day: localDay(time), ids, number: item.number,
                status: item.status, total: item.total
            };
        });
    }

    function columns(row) {
        return [row.day, row.type, row.number, row.ids.join(" / "), row.status, row.total];
    }

    function exportHistory(table, results) {
        function quote(value) {
            const text = String(value).replace(/[\r\n\t]/g, " ");
            const safe = /^\s*[=+\-@]/.test(text) ? "'" + text : text;
            return '"' + safe.replace(/"/g, '""') + '"';
        }
        const header = Array.from(table.querySelectorAll("th"), cell => cell.textContent.trim());
        const csv = [header, ...results.map(columns)].map(row => row.map(quote).join(";")).join("\r\n");
        const link = document.createElement("a");
        link.href = URL.createObjectURL(new Blob(["\uFEFF", csv], { type: "text/csv;charset=utf-8" }));
        link.download = "fiscal-" + localDay(Date.now()) + ".csv";
        link.click();
        setTimeout(() => URL.revokeObjectURL(link.href), 1000);
    }

    function mountHistory(section) {
        const form = section.querySelector("form");
        const fields = form.elements;
        const status = section.querySelector("[data-history-status]");
        const table = section.querySelector(".gb-table-wrapper");
        const body = table.querySelector("tbody");
        const pager = section.querySelector(".gb-pagination");
        const prev = pager.querySelector("[data-prev]");
        const next = pager.querySelector("[data-next]");
        const refresh = form.querySelector("[data-refresh]");
        const download = form.querySelector("[data-export]");
        const lifetime = new AbortController();
        let request, timer, rows, results = [], page = 0;

        function render() {
            if (!rows) return;
            const { q, type, status: state, from, to } = fields;
            const query = q.value.trim().toLowerCase();
            const digits = /^[\d./\s-]+$/.test(query) && query.replace(/\D/g, "");
            from.max = to.value;
            to.min = from.value;
            results = rows.filter(row =>
                (!type.value || row.type === type.value) &&
                (!state.value || row.status === state.value) &&
                (!from.value || row.day >= from.value) && (!to.value || row.day <= to.value) &&
                (!query || row.number.toLowerCase().includes(query) || row.status.toLowerCase().includes(query) ||
                    (digits && row.ids.some(id => id.replace(/\D/g, "").includes(digits))))
            );
            const pages = Math.ceil(results.length / pageSize);
            page = Math.max(0, Math.min(page, pages - 1));
            const start = page * pageSize;
            const visible = results.slice(start, start + pageSize);
            body.replaceChildren();
            for (const row of visible) {
                const line = body.insertRow();
                for (const value of columns(row)) line.insertCell().textContent = value;
                line.lastElementChild.className = "num";
            }
            status.textContent = results.length ? (start + 1) + "–" + (start + visible.length) + " / " + results.length
                : tr("label-no-results", "No results found");
            pager.hidden = pages < 2;
            prev.disabled = page === 0;
            next.disabled = page + 1 >= pages;
            pager.querySelector("span").textContent = (page + 1) + " / " + pages;
            table.hidden = !results.length;
            download.disabled = refresh.disabled || !results.length;
        }

        function clear() {
            clearTimeout(timer);
            request?.abort();
            rows = null;
            results = [];
            body.replaceChildren();
            table.hidden = pager.hidden = download.disabled = true;
            refresh.disabled = false;
            status.textContent = "";
        }

        function dispose() {
            clear();
            lifetime.abort();
        }

        async function load() {
            if (!section.isConnected) return dispose();
            clearTimeout(timer);
            request?.abort();
            request = new AbortController();
            const signal = request.signal;
            refresh.disabled = download.disabled = true;
            if (!rows) status.textContent = tr("status-loading", "Loading…");
            try {
                const batches = await Promise.all(["NFe", "NFSe", "CTe"].map(type => documents(type, signal)));
                if (signal.aborted) return;
                if (!section.isConnected) return dispose();
                rows = batches.flat().sort((a, b) => b.time - a.time);
                const select = fields.namedItem("status");
                const selected = select.value;
                const states = new Set(rows.map(row => row.status));
                if (selected) states.add(selected);
                select.replaceChildren(select.options[0], ...Array.from(states).sort().map(s => new Option(s, s)));
                select.value = selected;
                refresh.disabled = false;
                render();
                timer = setTimeout(load, 60000);
            } catch (error) {
                if (signal.aborted) return;
                clear();
                status.textContent = tr("brazil-service-unavailable", "The tax service did not answer. Nothing was submitted.");
            }
        }

        form.addEventListener("submit", event => event.preventDefault());
        form.addEventListener("input", () => { page = 0; render(); });
        refresh.addEventListener("click", load);
        download.addEventListener("click", () => exportHistory(table, results));
        function move(delta) {
            page += delta;
            render();
            table.focus({ preventScroll: true });
            table.scrollIntoView({ block: "start" });
        }
        prev.addEventListener("click", () => move(-1));
        next.addEventListener("click", () => move(1));
        section.addEventListener("htmx:beforeCleanupElement", event => {
            if (event.target === section) dispose();
        });
        function resetSession() {
            clear();
            form.reset();
            fields.namedItem("status").options.length = 1;
            fields.namedItem("from").max = "";
            fields.namedItem("to").min = "";
            page = 0;
        }
        window.addEventListener("gb:session:cleared", resetSession, { signal: lifetime.signal });
        window.addEventListener("gb:session:ready", () => { resetSession(); load(); }, { signal: lifetime.signal });
        load();
        return dispose;
    }

    let disposeHistory;
    function syncHistory() {
        disposeHistory?.();
        const section = root.querySelector("#gb-brazil-content .gb-history");
        disposeHistory = section ? mountHistory(section) : null;
    }
    root.addEventListener("htmx:afterSwap", event => {
        if (event.detail.target?.id === "gb-brazil-content") syncHistory();
    });
    syncHistory();

    (function init() {
        var tabs = getTabs();
        if (!tabs.length) return;
        var active = tabs.filter(function(b){ return b.classList.contains('active') || b.getAttribute('aria-selected') === 'true'; })[0] || tabs[0];
        activateTab(active);
    })();
})();
