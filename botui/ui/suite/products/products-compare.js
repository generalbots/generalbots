/* #3512 — compare two price lists for one product at a date. The preview is a
   local calculation; only "Apply override" writes, and it writes the base price
   through the existing product endpoint. No cost or unpublished field is shown. */
(function () {
    "use strict";

    const helpers = window.GBProductsWindow || {};
    const registry = window.__gbProductsRegistry || null;
    function detectFallbackRoot() {
        const script = document.currentScript;
        if (script && script.closest) {
            const host = script.closest(".window-element, .window-element-glass, .window");
            if (host) return host;
            const content = script.closest(".gb-window-content");
            if (content) return content;
        }
        return document;
    }
    const root = (helpers.detectRoot && helpers.detectRoot()) || detectFallbackRoot();
    const instances = window.__gbProductsCompareInstances || (window.__gbProductsCompareInstances = []);
    const previousInstance = instances.find((item) => item && item.root === root);
    if (previousInstance && typeof previousInstance.dispose === "function") previousInstance.dispose();
    let disposed = false;
    let unsubscribe = null;
    let listsController = null;
    let listsToken = 0;
    let watchCleanup = null;
    const rootListeners = [];

    function byId(id) {
        if (helpers.byId) return helpers.byId(root, id);
        if (root && root !== document && typeof root.querySelector === "function") {
            const found = root.querySelector('[id="' + id + '"]');
            if (found) return found;
        }
        return document.getElementById(id);
    }
    function csrfToken() {
        try {
            const match = String(document.cookie || "").match(/(?:^|;\s*)csrf_token=([^;]+)/);
            return match ? decodeURIComponent(match[1]) : "";
        } catch (error) {
            return "";
        }
    }
    function scopeQuery(selector) {
        if (root && typeof root.querySelector === "function") return root.querySelector(selector);
        return document.querySelector(selector);
    }
    function isLive() {
        if (disposed) return false;
        if (helpers.isLiveRoot) return helpers.isLiveRoot(root);
        if (root && root.isConnected === false) return false;
        if (root && root !== document && root !== document.body && typeof document.contains === "function" && root.isConnected !== true && !document.contains(root)) return false;
        return true;
    }
    function listen(target, type, handler, options) {
        if (!target || typeof target.addEventListener !== "function") return;
        target.addEventListener(type, handler, options);
        rootListeners.push({ target, type, handler, options });
    }
    function eventInRoot(event) {
        const target = event && event.target;
        if (!target) return false;
        if (root === document || root === document.body || root === document.documentElement) return true;
        if (target === root) return true;
        return typeof root.contains === "function" && root.contains(target);
    }

    const state = {
        product: null,
        lists: [],
        listsLoaded: false,
        listsFailed: false,
        listsRequest: null,
        date: "",
        edit: { pendingPrice: null },
        trigger: null,
        chatPanel: null
    };
    /* A base-price PUT belongs to the product it was fired for. */
    const pendingSaves = new Set();
    const layout = window.GBProductsCompareLayout || { capture: () => null, enter: (host, close) => close?.focus?.({ preventScroll: true }), restore: (host, trigger) => trigger?.focus?.({ preventScroll: true }), watch: () => {} };

    function t(key, fallback, params) {
        const text = window.gbT?.(key, fallback, params) || fallback;
        return Object.keys(params || {}).reduce(
            (out, name) => out.split("{" + name + "}").join(String(params[name])), text);
    }

    function round2(value) {
        return Math.round((Number(value) + Number.EPSILON) * 100) / 100;
    }
    function money(value, currency) {
        const amount = Number(value || 0);
        try {
            return new Intl.NumberFormat(undefined, {
                style: "currency",
                currency: currency || "USD",
                minimumFractionDigits: 2,
                maximumFractionDigits: 2
            }).format(amount);
        } catch (error) {
            return (currency || "USD") + " " + amount.toFixed(2);
        }
    }

    function el(tag, className, text) {
        const node = document.createElement(tag);
        if (className) node.className = className;
        if (text !== undefined) node.textContent = text;
        return node;
    }
    function panel() {
        return byId("products-compare");
    }
    function setStatus(message, tone) {
        const node = byId("products-compare-status");
        if (!node) return;
        node.textContent = message || "";
        node.dataset.tone = tone || "";
    }
    function today() {
        const date = new Date();
        const year = date.getFullYear();
        const month = String(date.getMonth() + 1).padStart(2, "0");
        const day = String(date.getDate()).padStart(2, "0");
        return year + "-" + month + "-" + day;
    }

    function validDateOnly(value) {
        const match = /^(\d{4})-(\d{2})-(\d{2})$/.exec(String(value || ""));
        if (!match) return false;
        const year = Number(match[1]);
        const month = Number(match[2]);
        const day = Number(match[3]);
        if (month < 1 || month > 12 || day < 1) return false;
        const leapYear = year % 4 === 0 && (year % 100 !== 0 || year % 400 === 0);
        const daysInMonth = [31, leapYear ? 29 : 28, 31, 30, 31, 30,
            31, 31, 30, 31, 30, 31][month - 1];
        return day <= daysInMonth;
    }

    function dateInRange(list, date) {
        const from = list.valid_from ? String(list.valid_from).slice(0, 10) : "";
        const to = list.valid_until ? String(list.valid_until).slice(0, 10) : "";
        if (!validDateOnly(date) || (from && !validDateOnly(from)) || (to && !validDateOnly(to))) return false;
        return (!from || date >= from) && (!to || date <= to);
    }

    function sameCurrency(left, right) {
        const a = String(left || "USD").trim().toUpperCase();
        const b = String(right || "USD").trim().toUpperCase();
        return a === b;
    }

    function applicableLists() {
        const currency = state.product ? state.product.currency : "";
        return state.lists.filter((list) => sameCurrency(list.currency, currency));
    }

    function effective(base, list, date) {
        if (!list) {
            return { price: base, available: true, source: t("products-compare-source-base", "Base price"), range: "" };
        }
        const range = [list.valid_from, list.valid_until].filter(Boolean)
            .map((value) => String(value).slice(0, 10)).join(" → ") ||
            t("products-compare-no-end", "open-ended");
        const productCurrency = state.product ? state.product.currency : "";
        if (productCurrency && !sameCurrency(list.currency, productCurrency)) {
            return {
                price: null, available: false, range: range, reason: "currency",
                source: t("products-compare-source-currency", "Not available in this currency")
            };
        }
        if (!dateInRange(list, date)) {
            return {
                price: null, available: false, range: range, reason: "date",
                source: t("products-compare-source-inactive", "Not active on this date")
            };
        }
        const discount = Number(list.discount_percent || 0);
        if (!Number.isFinite(discount) || discount < 0 || discount > 100) {
            return {
                price: null, available: false, range: range, reason: "rule",
                source: t("products-compare-unavailable", "Unavailable")
            };
        }
        return {
            price: round2(base * (1 - discount / 100)),
            available: true,
            source: discount > 0
                ? t("products-compare-source-list", "{name} ({discount}% off)", { name: list.name, discount: String(discount) })
                : t("products-compare-source-list-flat", "{name} (base)", { name: list.name }),
            range: range,
            discount: discount
        };
    }

    function overlapText(listA, listB, baseA, baseB) {
        if (!listA || !listB || !baseA.available || !baseB.available) return "";
        const startA = listA.valid_from ? String(listA.valid_from).slice(0, 10) : "0000-01-01";
        const endA = listA.valid_until ? String(listA.valid_until).slice(0, 10) : "9999-12-31";
        const startB = listB.valid_from ? String(listB.valid_from).slice(0, 10) : "0000-01-01";
        const endB = listB.valid_until ? String(listB.valid_until).slice(0, 10) : "9999-12-31";
        const start = startA > startB ? startA : startB;
        const end = endA < endB ? endA : endB;
        if (start > end) return "";
        return t("products-compare-overlap", "These lists overlap from {start} to {end}.", {
            start: start === "0000-01-01" ? t("products-compare-no-start", "the beginning") : start,
            end: end === "9999-12-31" ? t("products-compare-no-end", "open-ended") : end
        });
    }

    function chooseList(id) {
        return state.lists.find((list) => String(list.id) === String(id)) || null;
    }

    function populate(select, selected) {
        if (!select) return;
        select.replaceChildren();
        const baseOption = el("option", "", t("products-compare-source-base", "Base price"));
        baseOption.value = "";
        select.append(baseOption);
        applicableLists().forEach((list) => {
            const option = el("option", "", [list.name, list.currency].filter(Boolean).join(" · "));
            option.value = String(list.id);
            select.append(option);
        });
        select.value = selected || "";
        if (select.value !== String(selected || "")) select.value = "";
    }

    function unavailableNote(listA, a, listB, b, productCurrency) {
        const entries = [[listA, a], [listB, b]];
        for (const [list, entry] of entries) {
            if (!list || entry.available) continue;
            if (entry.reason === "currency") {
                return t("products-compare-currency-note",
                    "{name} is in {listCurrency}; this product is priced in {productCurrency}. Nothing is converted.", {
                        name: list.name,
                        listCurrency: list.currency || "—",
                        productCurrency: productCurrency || "—"
                    });
            }
            if (entry.reason === "date") {
                return t("products-compare-inactive-note",
                    "One list is not active on the selected date. Change the date or choose another list.");
            }
            return t("products-compare-unavailable-note",
                "{name} cannot be applied to this product. Choose another list or the base price.", {
                    name: list.name
                });
        }
        return t("products-compare-inactive-note",
            "One list is not active on the selected date. Change the date or choose another list.");
    }

    function renderFacts() {
        const host = byId("products-compare-facts");
        if (!host || !state.product) return;
        const product = state.product;
        host.replaceChildren();
        [["products-sku", "SKU", product.sku || "—"],
            ["products-category", "Category", product.category || "—"],
            ["products-compare-base", "Base price", money(product.price, product.currency)],
            ["billing-currency", "Currency", product.currency || ""],
            ["products-unit", "Unit", product.unit || ""]].forEach(([key, fallback, value]) => {
            const row = el("div", "products-compare-fact");
            row.append(el("span", "products-compare-fact-label", t(key, fallback)));
            row.append(el("span", "products-compare-fact-value", value));
            host.append(row);
        });
    }

    function render() {
        if (!state.product) return;
        renderListError();
        const dateInput = byId("products-compare-date");
        const date = (dateInput && dateInput.value) || state.date || today();
        state.date = date;
        const base = Number(state.product.price || 0);
        const selectA = byId("products-compare-list-a");
        const selectB = byId("products-compare-list-b");
        const chosenA = selectA ? selectA.value : "";
        const chosenB = selectB ? selectB.value : "";
        const listA = chooseList(chosenA);
        const listB = chooseList(chosenB);
        const a = effective(base, listA, date);
        const b = effective(base, listB, date);
        renderFacts();

        const result = byId("products-compare-result");
        if (!result) return;
        result.replaceChildren();
        const rows = el("div", "products-compare-result-rows");
        [[t("products-compare-list-a", "List A"), a], [t("products-compare-list-b", "List B"), b]]
            .forEach(([label, entry]) => {
                const row = el("div", "products-compare-result-row");
                row.append(el("span", "products-compare-result-label", label));
                let unavailable = t("products-compare-inactive", "Not active");
                if (entry.reason === "currency" || entry.reason === "rule") {
                    unavailable = t("products-compare-unavailable", "Unavailable");
                }
                row.append(el("span", "products-compare-result-price",
                    entry.available ? money(entry.price, state.product.currency) : unavailable));
                row.append(el("span", "products-compare-result-source", entry.source));
                if (entry.range) row.append(el("span", "products-compare-result-range", entry.range));
                rows.append(row);
            });
        result.append(rows);
        if (a.available && b.available) {
            const difference = round2(a.price - b.price);
            result.append(el("p", "products-compare-difference",
                t("products-compare-difference", "Difference: {amount}", { amount: money(difference, state.product.currency) })));
            const overlap = overlapText(listA, listB, a, b);
            if (overlap) result.append(el("p", "products-compare-overlap", overlap));
        } else if ((chosenA && !listA) || (chosenB && !listB)) {
            result.append(el("p", "products-compare-inactive-note",
                t("products-compare-selection-unavailable",
                    "The selected list is no longer available for this product. Choose another list or the base price.")));
        } else {
            result.append(el("p", "products-compare-inactive-note",
                unavailableNote(listA, a, listB, b, state.product.currency)));
        }
    }

    function renderOverridePreview() {
        const input = byId("products-compare-override-value");
        const preview = byId("products-compare-preview");
        if (!input || !preview || !state.product) return;
        const value = Number(input.value || 0);
        const base = Number(state.product.price || 0);
        if (!input.value || !Number.isFinite(value) || value < 0) {
            preview.textContent = t("products-compare-preview-empty", "Enter an override to preview the difference before saving.");
            return;
        }
        const difference = round2(value - base);
        preview.textContent = t("products-compare-preview", "Base {base} → override {next} ({difference}).", {
            base: money(base, state.product.currency),
            next: money(value, state.product.currency),
            difference: money(difference, state.product.currency)
        });
    }

    /* #3464 — keep the base price usable when the price-list service fails; the
       inline error retries the single request the review needs. */
    function renderListError() {
        const node = byId("products-compare-list-error");
        if (!node) return;
        node.hidden = !(state.listsFailed && !state.listsLoaded);
        const retry = byId("products-compare-retry");
        if (retry) retry.disabled = !!state.listsRequest;
    }

    /* A loaded list is never fetched again; a retry already in flight is shared. */
    function loadLists() {
        if (disposed || !isLive() || state.listsLoaded) return Promise.resolve();
        if (!state.listsRequest) {
            const token = listsToken;
            const controller = typeof AbortController === "function" ? new AbortController() : null;
            listsController = controller;
            let request = null;
            request = (async function () {
                try {
                    const options = { credentials: "same-origin" };
                    if (controller) options.signal = controller.signal;
                    const response = await fetch("/api/products/price-lists", options);
                    if (!response.ok) throw new Error("lists " + response.status);
                    const lists = await response.json();
                    if (!isLive() || token !== listsToken) return;
                    state.lists = Array.isArray(lists) ? lists : [];
                    state.listsFailed = false;
                } catch (error) {
                    if (!isLive() || token !== listsToken || (error && error.name === "AbortError")) {
                        if (token === listsToken && state.listsRequest === request) state.listsRequest = null;
                        return;
                    }
                    window.console.warn("price lists unavailable", error);
                    state.lists = [];
                    state.listsFailed = true;
                } finally {
                    if (listsController === controller) listsController = null;
                }
                if (!isLive() || token !== listsToken) {
                    if (token === listsToken && state.listsRequest === request) state.listsRequest = null;
                    return;
                }
                state.listsLoaded = !state.listsFailed;
                if (state.listsRequest === request) state.listsRequest = null;
            })();
            state.listsRequest = request;
        }
        return state.listsRequest;
    }

    function clearListsCache() {
        listsToken += 1;
        if (listsController) {
            try { listsController.abort(); } catch (error) {
                if (window.console && console.warn) console.warn("price lists abort", error);
            }
            listsController = null;
        }
        state.lists = [];
        state.listsLoaded = false;
        state.listsFailed = false;
        state.listsRequest = null;
    }

    async function reloadLists() {
        if (!isLive()) return;
        const host = panel();
        if (!state.product || !host || host.hidden) return;
        const selectA = byId("products-compare-list-a");
        const selectB = byId("products-compare-list-b");
        const chosenA = selectA ? selectA.value : "";
        const chosenB = selectB ? selectB.value : "";
        await loadLists();
        if (!isLive() || !state.product) return;
        populate(selectA, chosenA);
        populate(selectB, chosenB);
        render();
        renderOverridePreview();
    }

    /* A saved price list invalidates the cached request so Compare sees it
       without reopening Products; an open review refreshes in place. */
    function refreshPriceLists() {
        if (!isLive()) return Promise.resolve();
        clearListsCache();
        return reloadLists();
    }
    function activeCompareInstance(scope) {
        const entry = registry && typeof registry.activeEntry === "function" ? registry.activeEntry(scope) : null;
        if (entry) {
            const found = instances.find((item) => item && item.root === entry.root && item.live());
            if (found) return found;
        }
        for (let i = instances.length - 1; i >= 0; i -= 1) {
            if (instances[i] && instances[i].live()) return instances[i];
        }
        return null;
    }
    window.productsPriceListsChanged = function (scope) {
        const found = activeCompareInstance(scope);
        return found ? found.refreshPriceLists() : Promise.resolve();
    };

    async function retryLists() {
        if (!isLive() || !state.product || state.listsLoaded || state.listsRequest) return;
        const pending = loadLists();
        render();
        await pending;
        if (!isLive() || !state.product) return;
        const lists = applicableLists();
        populate(byId("products-compare-list-a"), lists[0] ? String(lists[0].id) : "");
        populate(byId("products-compare-list-b"), lists[1] ? String(lists[1].id) : (lists[0] ? String(lists[0].id) : ""));
        render();
    }

    function cardFor(id) {
        return scopeQuery('.product-card[data-id="' + id + '"]');
    }

    /* Confirmation belongs to one edit: any newer draft, list or date replaces it. */
    function clearPreview() {
        const preview = byId("products-compare-preview");
        if (preview) preview.textContent = "";
    }

    function resetConfirmation() {
        state.edit = { pendingPrice: null };
        const apply = byId("products-compare-apply");
        if (apply) apply.textContent = t("products-compare-apply", "Apply override");
        setStatus("");
        clearPreview();
    }

    async function openReview(id, trigger) {
        if (!isLive()) return;
        const host = panel();
        if (!host) return;
        const card = cardFor(id);
        if (!card) return;
        const review = {
            id: card.dataset.id,
            name: card.dataset.name || "",
            sku: card.dataset.sku || "",
            category: card.dataset.category || "",
            price: card.dataset.price || "0",
            currency: card.dataset.currency || "USD",
            unit: card.dataset.unit || ""
        };
        state.product = review;
        state.trigger = trigger || document.activeElement;
        resetConfirmation();
        const applyButton = byId("products-compare-apply");
        if (applyButton) applyButton.disabled = pendingSaves.has(review.id);
        await loadLists();
        if (!isLive() || state.product !== review) return;
        byId("products-compare-item").textContent = review.name;
        const dateInput = byId("products-compare-date");
        if (dateInput) dateInput.value = today();
        const lists = applicableLists();
        populate(byId("products-compare-list-a"), lists[0] ? String(lists[0].id) : "");
        populate(byId("products-compare-list-b"), lists[1] ? String(lists[1].id) : (lists[0] ? String(lists[0].id) : ""));
        const override = byId("products-compare-override-value");
        if (override) override.value = "";
        layout.capture(host, review.id);
        host.hidden = false;
        renderListError();
        render();
        renderOverridePreview();
        layout.enter(host, byId("products-compare-close"));
    }

    function closeReview() {
        if (disposed) return;
        const host = panel();
        const productId = state.product ? state.product.id : "";
        if (host) host.hidden = true;
        const trigger = state.trigger;
        state.trigger = null;
        state.product = null;
        resetConfirmation();
        layout.restore(host, trigger, productId);
    }

    async function applyOverride() {
        if (!isLive()) return;
        const review = state.product;
        if (!review || pendingSaves.has(review.id)) return;
        const input = byId("products-compare-override-value");
        const apply = byId("products-compare-apply");
        if (!input || !apply) return;
        const dateInput = byId("products-compare-date");
        const listA = chooseList(byId("products-compare-list-a")?.value);
        const listB = chooseList(byId("products-compare-list-b")?.value);
        const date = (dateInput && dateInput.value) || today();
        if ([listA, listB].some((list) => list &&
            (!dateInRange(list, date) || !sameCurrency(list.currency, review.currency)))) {
            setStatus(t("products-compare-invalid-period",
                "The selected list is not active on this date. Choose another date or list."), "error");
            return;
        }
        const value = Number(input.value || 0);
        if (!input.value || !Number.isFinite(value) || value < 0) {
            setStatus(t("products-compare-invalid-price", "Enter a valid override price."), "error");
            input.focus();
            return;
        }
        const edit = state.edit;
        if (edit.pendingPrice !== value) {
            edit.pendingPrice = value;
            apply.textContent = t("products-compare-confirm", "Confirm override");
            setStatus(t("products-compare-confirm-preview",
                "Preview only: {price}. Click again to save this as the base price.", {
                    price: money(value, review.currency)
                }), "warn");
            return;
        }
        const { id, currency } = review;
        const host = panel();
        const ownsEdit = () => isLive() && panel() === host && state.product === review && state.edit === edit;
        pendingSaves.add(id);
        apply.disabled = true;
        setStatus(t("products-compare-saving", "Saving the override…"));
        try {
            const headers = { "Content-Type": "application/json" };
            const csrf = csrfToken();
            if (csrf) headers["X-CSRF-Token"] = csrf;
            const response = await fetch("/api/products/items/" + encodeURIComponent(id), {
                method: "PUT",
                credentials: "same-origin",
                headers: headers,
                body: JSON.stringify({ price: value })
            });
            if (!response.ok) throw new Error("product " + response.status);
            const saved = await response.json();
            const price = String(saved.price ?? value);
            if (!isLive()) return;
            const card = cardFor(id);
            if (card) card.dataset.price = price;
            const priceNode = card && card.querySelector(".product-price");
            if (priceNode) priceNode.textContent = money(price, currency);
            if (panel() !== host || state.product?.id !== id) return;
            state.product.price = price;
            const currentEdit = ownsEdit();
            if (currentEdit) {
                input.value = "";
                resetConfirmation();
            }
            render();
            renderOverridePreview();
            if (currentEdit) {
                setStatus(t("products-compare-saved", "The new base price is saved. The catalog shows the refreshed price."), "success");
                refreshCatalog();
            }
        } catch (error) {
            window.console.error("price override failed", error);
            if (ownsEdit()) {
                setStatus(t("products-compare-save-failed", "The override was not saved. Your edits are still here."), "error");
            }
        } finally {
            pendingSaves.delete(id);
            if (isLive() && panel() === host && state.product?.id === id) apply.disabled = pendingSaves.has(id);
        }
    }

    function refreshCatalog() {
        const entry = registry && typeof registry.entryForRoot === "function" ? registry.entryForRoot(root) : null;
        if (entry && typeof entry.refresh === "function") return entry.refresh();
        if (typeof window.refreshProductsView === "function") return window.refreshProductsView(root);
        if (window.htmx && typeof window.htmx.ajax === "function") window.htmx.ajax("GET", "/api/ui/products/items", { target: scopeQuery("#products-grid") || "#products-grid", swap: "innerHTML" });
    }

    function openChat() {
        if (!isLive()) return;
        const host = byId("products-chat-host");
        if (!host || !state.product) return;
        if (!window.GBEntityChat || typeof window.GBEntityChat.attach !== "function") {
            setStatus(t("entity-chat-chat-unavailable", "Chat is not available here."), "error");
            return;
        }
        const listA = chooseList(byId("products-compare-list-a")?.value);
        const listB = chooseList(byId("products-compare-list-b")?.value);
        const date = byId("products-compare-date")?.value || today();
        const productId = state.product.id;
        host.hidden = false;
        state.chatPanel = window.GBEntityChat.attach(host, {
            entity: { type: "product", id: state.product.id, name: state.product.name },
            context: t("products-chat-context",
                "Product {name}; base {base}; currency {currency}; unit {unit}. Compare list {listA} and {listB} on {date}. Use only the displayed base price, list rules and effective range; do not include costs or unrelated records.", {
                    name: state.product.name,
                    base: money(state.product.price, state.product.currency),
                    currency: state.product.currency,
                    unit: state.product.unit || "—",
                    listA: listA ? listA.name : t("products-compare-source-base", "Base price"),
                    listB: listB ? listB.name : t("products-compare-source-base", "Base price"),
                    date: date
                }),
            question: t("products-chat-question", "Explain the effective price rule for this item and list."),
            recheck: function () { return { allowed: !!(state.product && state.product.id === productId) }; },
            id: state.product.id
        });
        const textarea = host.querySelector("textarea");
        if (textarea) textarea.focus();
    }

    listen(root, "click", function (event) {
        if (!isLive() || !eventInRoot(event)) return;
        const button = event.target && event.target.closest ? event.target.closest("[data-compare-product]") : null;
        if (!button) return;
        event.preventDefault();
        openReview(button.dataset.compareProduct, button);
    });

    listen(root, "change", function (event) {
        if (!isLive() || !eventInRoot(event)) return;
        const controls = ["products-compare-date", "products-compare-list-a", "products-compare-list-b"];
        if (!controls.includes(event.target?.id)) return;
        resetConfirmation();
        render();
    });

    listen(root, "input", function (event) {
        if (!isLive() || !eventInRoot(event)) return;
        if (event.target?.id !== "products-compare-override-value") return;
        resetConfirmation();
        renderOverridePreview();
    });

    const init = function () {
        if (disposed) return;
        const actions = { close: closeReview, apply: applyOverride, chat: openChat, retry: retryLists };
        for (const [action, handler] of Object.entries(actions)) {
            let button = byId("products-compare-" + action);
            if (button) button.addEventListener("click", handler);
        }
        if (typeof layout.watch === "function") watchCleanup = layout.watch(panel(), closeReview);
        const date = byId("products-compare-date");
        if (date) date.value = today();
    };

    function dispose() {
        if (disposed) return;
        disposed = true;
        clearListsCache();
        rootListeners.splice(0).reverse().forEach((entry) => {
            try {
                entry.target.removeEventListener(entry.type, entry.handler, entry.options);
            } catch (error) {
                if (window.console && console.warn) console.warn("products compare cleanup", error);
            }
        });
        if (typeof watchCleanup === "function") {
            try { watchCleanup(); } catch (error) {
                if (window.console && console.warn) console.warn("products compare layout cleanup", error);
            }
            watchCleanup = null;
        }
        state.product = null;
        state.trigger = null;
        state.edit = { pendingPrice: null };
        state.lists = [];
        state.listsLoaded = false;
        state.listsFailed = false;
        state.listsRequest = null;
        const index = instances.indexOf(api);
        if (index !== -1) instances.splice(index, 1);
        if (root && root.__gbProductsCompare === api) delete root.__gbProductsCompare;
        if (typeof unsubscribe === "function") {
            try { unsubscribe(); } catch (error) {
                if (window.console && console.warn) console.warn("products compare dispose", error);
            }
            unsubscribe = null;
        }
    }

    const api = {
        root,
        live: isLive,
        refreshPriceLists,
        dispose
    };
    instances.push(api);
    if (root && root.nodeType === 1) root.__gbProductsCompare = api;
    if (helpers.registerDispose) {
        unsubscribe = helpers.registerDispose(root, dispose);
    } else if (window.GBAppLifecycle && typeof window.GBAppLifecycle.instanceId === "function" &&
        typeof window.GBAppLifecycle.onDispose === "function") {
        const instance = window.GBAppLifecycle.instanceId(root);
        if (instance) unsubscribe = window.GBAppLifecycle.onDispose(instance, dispose);
    }

    if (document.readyState === "loading") listen(document, "DOMContentLoaded", init, { once: true });
    else init();
})();
