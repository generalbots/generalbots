(function () {
    "use strict";

    function create(ctx) {
        var root = ctx.root;
        var state = ctx.state;
        var q = ctx.q;
        var t = ctx.t;
        var MAX_TABS = 10;
        var SCROLL_STEP = 180;

        function sanitize(value) {
            var div = document.createElement("div");
            div.textContent = value == null ? "" : String(value);
            return div.innerHTML;
        }

        function tabCloseLabel(index) {
            return t("browser-close-tab", "Close tab") + " " + (index + 1);
        }

        function focusTab(index) {
            var tab = root.querySelector('.browser-tab-select[data-select="' + index + '"]');
            if (tab) tab.focus();
        }

        function updateTabs() {
            var tabsBar = q("browser-tabs-bar");
            if (!tabsBar) return;
            var focused = root.querySelector(".browser-tab-select:focus");
            var focusedIndex = focused ? parseInt(focused.getAttribute("data-select"), 10) : -1;
            var html = "";
            for (var i = 0; i < state.pages.length; i++) {
                var selected = i === state.activePage;
                var title = state.pages[i].title || t("browser-new-tab", "New Tab");
                var closeLabel = sanitize(tabCloseLabel(i));
                html += '<div class="browser-tab' + (selected ? " active" : "") + '" data-idx="' + i + '">' +
                    '<button type="button" class="browser-tab-select" role="tab" data-select="' + i +
                    '" aria-selected="' + selected + '" tabindex="' + (selected ? 0 : -1) +
                    '" title="' + sanitize(title) + '">' +
                    '<span class="browser-tab-title">' + sanitize(state.pages[i].loading ?
                        t("browser-loading", "Loading…") + " · " : "") + sanitize(title) + "</span></button>" +
                    '<button type="button" class="browser-tab-close" data-close="' + i +
                    '" aria-label="' + closeLabel + '" title="' + closeLabel + '">&times;</button></div>';
            }
            if (state.pages.length < MAX_TABS) {
                html += '<button type="button" class="browser-tab-add" data-add="1" aria-label="' +
                    sanitize(t("browser-new-tab", "New Tab")) + '" aria-keyshortcuts="Control+T">+</button>';
            }
            tabsBar.innerHTML = html;
            if (focusedIndex !== -1) focusTab(Math.min(focusedIndex, state.pages.length - 1));
        }

        function addTab() {
            if (state.pages.length >= MAX_TABS) {
                ctx.tabLimit();
                return;
            }
            var index = state.pages.length;
            var host = ctx.createPageContent(index);
            state.pages.push({
                title: t("browser-new-tab", "New Tab"), url: "", pageEl: host, history: [], historyIndex: -1,
                loading: false, statusText: t("status-ready", "Ready"), statusState: "ready", info: "",
                embedKind: null, abort: null, timer: null, loadToken: 0, find: { query: "", count: 0 }
            });
            switchTab(index, { focus: true });
        }

        function closeTab(index) {
            if (state.pages.length <= 1) {
                ctx.lastTab();
                return;
            }
            if (index < 0 || index >= state.pages.length) return;
            var page = state.pages[index];
            ctx.cancelPage(page);
            if (ctx.onTabClosed && page) {
                ctx.onTabClosed({
                    url: page.url || "",
                    title: page.title || "",
                    history: (page.history || []).slice(),
                    historyIndex: page.historyIndex
                });
            }
            if (page && page.pageEl) page.pageEl.remove();
            state.pages.splice(index, 1);
            if (index < state.activePage) state.activePage -= 1;
            if (state.activePage >= state.pages.length) state.activePage = state.pages.length - 1;
            if (state.activePage < 0) state.activePage = 0;
            state.pages.forEach(function (item, i) {
                if (item.pageEl) item.pageEl.dataset.page = i;
            });
            switchTab(state.activePage);
            focusTab(Math.min(index, state.pages.length - 1));
        }

        function switchTab(index, options) {
            if (index < 0 || index >= state.pages.length) return;
            var current = ctx.pageEl(state.activePage);
            if (current) current.classList.remove("active");
            state.activePage = index;
            var host = ctx.pageEl(index);
            if (host) host.classList.add("active");
            ctx.onActivated(state.pages[index]);
            updateTabs();
            if (options && options.focus) focusTab(index);
        }

        function scrollTabs(direction) {
            var tabsBar = q("browser-tabs-bar");
            if (!tabsBar) return;
            if (typeof tabsBar.scrollBy === "function") {
                tabsBar.scrollBy({ left: direction * SCROLL_STEP, behavior: "smooth" });
            } else {
                tabsBar.scrollLeft += direction * SCROLL_STEP;
            }
        }

        function onClick(event) {
            var close = event.target.closest("[data-close]");
            if (close) {
                event.preventDefault();
                event.stopPropagation();
                closeTab(parseInt(close.getAttribute("data-close"), 10));
                return;
            }
            var add = event.target.closest("[data-add]");
            if (add) { addTab(); return; }
            var select = event.target.closest(".browser-tab-select");
            if (select) switchTab(parseInt(select.getAttribute("data-select"), 10), { focus: true });
        }

        function onKeyDown(event) {
            var select = event.target.closest(".browser-tab-select");
            if (!select) return;
            var index = parseInt(select.getAttribute("data-select"), 10);
            var next = null;
            if (event.key === "ArrowRight") next = Math.min(state.pages.length - 1, index + 1);
            else if (event.key === "ArrowLeft") next = Math.max(0, index - 1);
            else if (event.key === "Home") next = 0;
            else if (event.key === "End") next = state.pages.length - 1;
            else if (event.key === "Delete") { event.preventDefault(); closeTab(index); return; }
            if (next === null) return;
            event.preventDefault();
            switchTab(next, { focus: true });
        }

        function bind() {
            var tabsBar = q("browser-tabs-bar");
            if (tabsBar) {
                tabsBar.addEventListener("click", onClick);
                tabsBar.addEventListener("keydown", onKeyDown);
            }
            var prev = q("browser-tabs-prev");
            if (prev) prev.addEventListener("click", function () { scrollTabs(-1); });
            var next = q("browser-tabs-next");
            if (next) next.addEventListener("click", function () { scrollTabs(1); });
        }

        bind();

        return {
            updateTabs: updateTabs,
            focusTab: focusTab,
            addTab: addTab,
            closeTab: closeTab,
            switchTab: switchTab,
            scrollTabs: scrollTabs
        };
    }

    window.GBBrowserTabs = { create: create };
})();
