/* #3512 — compare two price lists for one product at a date. The preview is a
   local calculation; only "Apply override" writes, and it writes the base price
   through the existing product endpoint. No cost or unpublished field is shown. */
(function () {
    "use strict";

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
        return document.getElementById("products-compare");
    }
    function setStatus(message, tone) {
        const node = document.getElementById("products-compare-status");
        if (!node) return;
        node.textContent = message || "";
        node.dataset.tone = tone || "";
    }
    function today() {
        return new Date().toISOString().slice(0, 10);
    }

    function dateInRange(list, date) {
        const from = list.valid_from ? String(list.valid_from).slice(0, 10) : "";
        const to = list.valid_until ? String(list.valid_until).slice(0, 10) : "";
        return (!from || date >= from) && (!to || date <= to);
    }

    function effective(base, list, date) {
        if (!list) {
            return { price: base, available: true, source: t("products-compare-source-base", "Base price"), range: "" };
        }
        const range = [list.valid_from, list.valid_until].filter(Boolean)
            .map((value) => String(value).slice(0, 10)).join(" → ") ||
            t("products-compare-no-end", "open-ended");
        if (!dateInRange(list, date)) {
            return {
                price: null, available: false, range: range,
                source: t("products-compare-source-inactive", "Not active on this date")
            };
        }
        const discount = Number(list.discount_percent || 0);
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
        state.lists.forEach((list) => {
            const option = el("option", "", [list.name, list.currency].filter(Boolean).join(" · "));
            option.value = String(list.id);
            select.append(option);
        });
        select.value = selected || "";
    }

    function renderFacts() {
        const host = document.getElementById("products-compare-facts");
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
        const dateInput = document.getElementById("products-compare-date");
        const date = (dateInput && dateInput.value) || state.date || today();
        state.date = date;
        const base = Number(state.product.price || 0);
        const listA = chooseList(document.getElementById("products-compare-list-a")?.value);
        const listB = chooseList(document.getElementById("products-compare-list-b")?.value);
        const a = effective(base, listA, date);
        const b = effective(base, listB, date);
        renderFacts();

        const result = document.getElementById("products-compare-result");
        if (!result) return;
        result.replaceChildren();
        const rows = el("div", "products-compare-result-rows");
        [[t("products-compare-list-a", "List A"), a], [t("products-compare-list-b", "List B"), b]]
            .forEach(([label, entry]) => {
                const row = el("div", "products-compare-result-row");
                row.append(el("span", "products-compare-result-label", label));
                row.append(el("span", "products-compare-result-price",
                    entry.available ? money(entry.price, state.product.currency) : t("products-compare-inactive", "Not active")));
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
        } else {
            result.append(el("p", "products-compare-inactive-note",
                t("products-compare-inactive-note", "One list is not active on the selected date. Change the date or choose another list.")));
        }
        renderOverridePreview();
    }

    function renderOverridePreview() {
        const input = document.getElementById("products-compare-override-value");
        const preview = document.getElementById("products-compare-preview");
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
        const node = document.getElementById("products-compare-list-error");
        if (!node) return;
        node.hidden = !(state.listsFailed && !state.listsLoaded);
        const retry = document.getElementById("products-compare-retry");
        if (retry) retry.disabled = !!state.listsRequest;
    }

    /* A loaded list is never fetched again; a retry already in flight is shared. */
    function loadLists() {
        if (state.listsLoaded) return Promise.resolve();
        if (!state.listsRequest) {
            state.listsRequest = (async function () {
                try {
                    const response = await fetch("/api/products/price-lists", { credentials: "same-origin" });
                    if (!response.ok) throw new Error("lists " + response.status);
                    const lists = await response.json();
                    state.lists = Array.isArray(lists) ? lists : [];
                    state.listsFailed = false;
                } catch (error) {
                    window.console.warn("price lists unavailable", error);
                    state.lists = [];
                    state.listsFailed = true;
                }
                state.listsLoaded = !state.listsFailed;
                state.listsRequest = null;
            })();
        }
        return state.listsRequest;
    }

    async function retryLists() {
        if (!state.product || state.listsLoaded || state.listsRequest) return;
        const pending = loadLists();
        render();
        await pending;
        populate(document.getElementById("products-compare-list-a"), state.lists[0] ? String(state.lists[0].id) : "");
        populate(document.getElementById("products-compare-list-b"), state.lists[1] ? String(state.lists[1].id) : (state.lists[0] ? String(state.lists[0].id) : ""));
        render();
    }

    function cardFor(id) {
        return document.querySelector('.product-card[data-id="' + id + '"]');
    }

    /* Confirmation belongs to one edit: any newer draft, list or date replaces it. */
    function resetConfirmation() {
        state.edit = { pendingPrice: null };
        const apply = document.getElementById("products-compare-apply");
        if (apply) apply.textContent = t("products-compare-apply", "Apply override");
        setStatus("");
    }

    async function openReview(id, trigger) {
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
        const applyButton = document.getElementById("products-compare-apply");
        if (applyButton) applyButton.disabled = pendingSaves.has(review.id);
        await loadLists();
        if (state.product !== review) return;
        document.getElementById("products-compare-item").textContent = review.name;
        const dateInput = document.getElementById("products-compare-date");
        if (dateInput) dateInput.value = today();
        populate(document.getElementById("products-compare-list-a"), state.lists[0] ? String(state.lists[0].id) : "");
        populate(document.getElementById("products-compare-list-b"), state.lists[1] ? String(state.lists[1].id) : (state.lists[0] ? String(state.lists[0].id) : ""));
        const override = document.getElementById("products-compare-override-value");
        if (override) override.value = "";
        layout.capture(host, review.id);
        host.hidden = false;
        renderListError();
        render();
        layout.enter(host, document.getElementById("products-compare-close"));
    }

    function closeReview() {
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
        const review = state.product;
        if (!review || pendingSaves.has(review.id)) return;
        const input = document.getElementById("products-compare-override-value");
        const apply = document.getElementById("products-compare-apply");
        if (!input || !apply) return;
        const dateInput = document.getElementById("products-compare-date");
        const listA = chooseList(document.getElementById("products-compare-list-a")?.value);
        const listB = chooseList(document.getElementById("products-compare-list-b")?.value);
        const date = (dateInput && dateInput.value) || today();
        if ([listA, listB].some((list) => list && !dateInRange(list, date))) {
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
        const ownsEdit = () => panel() === host && state.product === review && state.edit === edit;
        pendingSaves.add(id);
        apply.disabled = true;
        setStatus(t("products-compare-saving", "Saving the override…"));
        try {
            const response = await fetch("/api/products/items/" + encodeURIComponent(id), {
                method: "PUT",
                credentials: "same-origin",
                headers: { "Content-Type": "application/json" },
                body: JSON.stringify({ price: value })
            });
            if (!response.ok) throw new Error("product " + response.status);
            const saved = await response.json();
            const price = String(saved.price ?? value);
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
            if (panel() === host && state.product?.id === id) apply.disabled = pendingSaves.has(id);
        }
    }

    function refreshCatalog() {
        if (typeof window.refreshProductsView === "function") return window.refreshProductsView();
        if (window.htmx && typeof window.htmx.ajax === "function") window.htmx.ajax("GET", "/api/ui/products/items", { target: "#products-grid", swap: "innerHTML" });
    }

    function openChat() {
        const host = document.getElementById("products-chat-host");
        if (!host || !state.product) return;
        if (!window.GBEntityChat || typeof window.GBEntityChat.attach !== "function") {
            setStatus(t("entity-chat-chat-unavailable", "Chat is not available here."), "error");
            return;
        }
        const listA = chooseList(document.getElementById("products-compare-list-a")?.value);
        const listB = chooseList(document.getElementById("products-compare-list-b")?.value);
        const date = document.getElementById("products-compare-date")?.value || today();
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

    document.addEventListener("click", function (event) {
        const button = event.target.closest?.("[data-compare-product]");
        if (!button) return;
        event.preventDefault();
        openReview(button.dataset.compareProduct, button);
    });

    document.addEventListener("change", function (event) {
        const controls = ["products-compare-date", "products-compare-list-a", "products-compare-list-b"];
        if (!controls.includes(event.target?.id)) return;
        resetConfirmation();
        render();
    });

    document.addEventListener("input", function (event) {
        if (event.target?.id !== "products-compare-override-value") return;
        resetConfirmation();
        renderOverridePreview();
    });

    const init = function () {
        const actions = { close: closeReview, apply: applyOverride, chat: openChat, retry: retryLists };
        for (const [action, handler] of Object.entries(actions)) {
            document.getElementById("products-compare-" + action)?.addEventListener("click", handler);
        }
        layout.watch(panel(), closeReview);
        const date = document.getElementById("products-compare-date");
        if (date) date.value = today();
    };
    if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", init, { once: true });
    else init();
})();
