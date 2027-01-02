/* #4226 — Products Sell in Cloud offer draft, preview, publish and retire. */
(function () {
    "use strict";
    const helpers = window.GBProductsWindow || {};
    const root = helpers.detectRoot?.() ||
        document.currentScript?.closest?.(".window-element, .window-element-glass, .window") ||
        document.currentScript?.closest?.(".gb-window-content") || document;
    if (root && typeof root.__gbProductsCloudDispose === "function") root.__gbProductsCloudDispose();
    let disposed = false;
    const rootListeners = [];
    const state = { products: [], lists: [], items: [], offers: [], offerId: "", version: "", dirty: false, expected: 0, previewKey: "", loaded: false, loading: false };
    function revisionKey(offerId, revision, version) { return [offerId, Number(revision), version || ""].join(":"); }
    function t(key, fallback, params) {
        let text = typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
        text = text || fallback;
        if (params && typeof params === "object") {
            Object.keys(params).forEach(function (name) { text = String(text).split("{" + name + "}").join(String(params[name])); });
        }
        return text;
    }
    function isLive() {
        if (disposed) return false;
        if (helpers.isLiveRoot) return helpers.isLiveRoot(root);
        if (root && root.isConnected === false) return false;
        if (root && root !== document && root !== document.body && typeof document.contains === "function" && root.isConnected !== true && !document.contains(root)) return false;
        return true;
    }
    function byId(id) { return helpers.byId ? helpers.byId(root, id) : (root && root.querySelector ? root.querySelector('[id="' + id + '"]') : document.getElementById(id)); }
    function listen(target, type, handler) {
        if (!target || typeof target.addEventListener !== "function") return;
        target.addEventListener(type, handler);
        rootListeners.push({ target: target, type: type, handler: handler });
    }
    function belongs(node) {
        if (!node) return false;
        if (!root || root === document || root === document.body || root === document.documentElement) return true;
        return node === root || (typeof root.contains === "function" && root.contains(node));
    }
    function esc(value) {
        return String(value == null ? "" : value).replace(/[&<>"']/g, function (ch) {
            return { "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[ch];
        });
    }
    function formatMinorAmount(amount, currency) {
        if (amount == null || String(amount).trim() === "") return "—";
        const code = String(currency || "").toUpperCase();
        const minor = Number(amount);
        if (!code || !Number.isSafeInteger(minor)) return String(amount == null ? "" : amount) + (code ? " " + code : "");
        try {
            const formatter = new Intl.NumberFormat(undefined, { style: "currency", currency: code });
            const digits = formatter.resolvedOptions().maximumFractionDigits;
            return formatter.format(minor / Math.pow(10, digits));
        } catch (_) {
            return String(amount) + " " + code;
        }
    }
    function toMinorAmount(amount, currency) {
        const code = String(currency || "").trim().toUpperCase();
        const text = String(amount == null ? "" : amount).trim();
        if (!code || !/^\d+(?:\.\d+)?$/.test(text)) return null;
        let digits;
        try {
            digits = new Intl.NumberFormat(undefined, { style: "currency", currency: code }).resolvedOptions().maximumFractionDigits;
        } catch (_) { return null; }
        const parts = text.split(".");
        const fraction = (parts[1] || "").replace(/0+$/, "");
        if (fraction.length > digits) return null;
        const whole = parts[0].replace(/^0+(?=\d)/, "");
        const scale = BigInt(Math.pow(10, digits));
        const minor = BigInt(whole) * scale + BigInt((fraction + "0".repeat(digits)).slice(0, digits) || "0");
        return minor <= BigInt(Number.MAX_SAFE_INTEGER) ? Number(minor) : null;
    }
    function status(message) {
        const node = byId("products-cloud-status");
        if (node) node.textContent = message || "";
    }
    function csrf() {
        try {
            const match = String(document.cookie || "").match(/(?:^|;\s*)csrf_token=([^;]+)/);
            return match ? decodeURIComponent(match[1]) : "";
        } catch (_) { return ""; }
    }
    async function api(path, options) {
        const opts = options || {};
        const headers = { "Accept": "application/json" };
        const token = csrf();
        if (token && opts.method && opts.method !== "GET") headers["X-CSRF-Token"] = token;
        const init = { method: opts.method || "GET", credentials: "include", headers: headers };
        if (opts.body !== undefined) {
            init.headers["Content-Type"] = "application/json";
            init.body = JSON.stringify(opts.body);
        }
        let res;
        try {
            res = await fetch(path, init);
        } catch (error) {
            return { ok: false, status: 0, data: { message: t("products-cloud-network-error", "Network error. Please try again.") } };
        }
        let data = {};
        const text = await res.text();
        if (text) { try { data = JSON.parse(text); } catch (_) { data = { message: text }; } }
        return { ok: res.ok, status: res.status, data: data };
    }
    function sourceConflict() {
        return t("products-cloud-source-conflict", "The draft or price list changed. Reload the offer, save and preview it again.");
    }
    function messageOf(result) {
        const data = result && result.data || {};
        if (data.code === "offer_conflict") {
            if (data.expected_revision === data.current_revision) return sourceConflict();
            return t("products-cloud-conflict", "Offer changed elsewhere (expected revision {expected}, current {current}). Reload and review the current revision.", { expected: data.expected_revision, current: data.current_revision });
        }
        return String(data.message || data.error || data.detail || ("HTTP " + (result && result.status)));
    }
    function splitValues(raw) {
        return String(raw || "").split(/[\n,]/).map(function (part) { return part.trim(); }).filter(Boolean);
    }
    function stringList(values) { return (Array.isArray(values) ? values : []).join("\n"); }
    function isoDate(value) {
        if (!value) return null;
        const date = new Date(value);
        return isNaN(date.getTime()) ? null : date.toISOString();
    }
    function toLocalInput(value) {
        if (!value) return "";
        const date = new Date(value);
        if (isNaN(date.getTime())) return "";
        const local = new Date(date.getTime() - date.getTimezoneOffset() * 60000);
        return local.toISOString().slice(0, 16);
    }
    function productName(id) {
        const found = state.products.filter(function (p) { return p.id === id; })[0];
        return found ? (found.name + (found.sku ? " (" + found.sku + ")" : "")) : id;
    }
    function populateProducts() {
        const select = byId("cloud-product-id");
        if (!select) return;
        select.innerHTML = '<option value="">' + esc(t("products-cloud-select-product", "Select product…")) + '</option>' + state.products.map(function (p) {
            return '<option value="' + esc(p.id) + '">' + esc(p.name) + (p.sku ? " — " + esc(p.sku) : "") + '</option>';
        }).join("");
    }
    function populateLists() {
        const select = byId("cloud-price-list-id");
        if (!select) return;
        select.innerHTML = '<option value="">' + esc(t("products-cloud-select-list", "Select price list…")) + '</option>' + state.lists.map(function (list) {
            return '<option value="' + esc(list.id) + '" data-currency="' + esc(list.currency) + '">' + esc(list.name) + ' (' + esc(list.currency) + ')</option>';
        }).join("");
    }
    function renderItemOptions() {
        const select = byId("cloud-price-list-item-id");
        if (!select) return;
        const productId = (byId("cloud-product-id") || {}).value || "";
        const items = state.items.filter(function (item) { return !productId || !item.product_id || item.product_id === productId; });
        select.innerHTML = '<option value="">' + esc(t("products-cloud-select-item", "Select price list item…")) + '</option>' + items.map(function (item) {
            const label = productName(item.product_id || productId) + " — " + item.price + (item.min_quantity > 1 ? " (min " + item.min_quantity + ")" : "");
            return '<option value="' + esc(item.id) + '" data-product-id="' + esc(item.product_id || "") + '">' + esc(label) + '</option>';
        }).join("");
    }
    async function loadItemsForList(listId) {
        state.items = [];
        if (listId) {
            const result = await api("/api/products/price-lists/" + encodeURIComponent(listId) + "/items");
            if (result.ok && Array.isArray(result.data)) state.items = result.data;
            else if (!result.ok) status(messageOf(result));
        }
        renderItemOptions();
    }
    function renderOffers() {
        const list = byId("products-cloud-offer-list");
        if (!list) return;
        if (!state.offers.length) {
            list.innerHTML = '<p class="offer-cloud-meta">' + esc(t("products-cloud-empty", "No Cloud offers for this seller branch yet.")) + '</p>';
            return;
        }
        list.innerHTML = state.offers.map(function (offer) {
            return '<article class="offer-cloud-item" role="listitem" data-offer-id="' + esc(offer.offer_id) + '">' +
                '<h4>' + esc(offer.public_name || offer.offer_code) + '</h4>' +
                '<div class="offer-cloud-meta">' +
                    '<span>' + esc(t("products-cloud-offer-code", "Offer code")) + ': ' + esc(offer.offer_code) + '</span>' +
                    '<span>' + esc(t("products-cloud-sku", "SKU")) + ': ' + esc(offer.sku) + '</span>' +
                    '<span>' + esc(t("products-cloud-period", "Billing period")) + ': ' + esc(offer.period) + '</span>' +
                    '<span>' + esc(t("products-cloud-currency", "Currency")) + ': ' + esc(offer.currency) + '</span>' +
                    '<span>' + esc(t("products-cloud-revision", "Revision")) + ': ' + esc(offer.current_revision) + '</span>' +
                    '<span class="offer-cloud-badge">' + esc(offer.state) + '</span>' +
                    (offer.has_unpublished_changes ? '<span class="offer-cloud-badge unpublished">' + esc(t("products-cloud-unpublished", "Unpublished changes")) + '</span>' : '') +
                '</div>' +
                '<div class="offer-cloud-actions">' +
                    '<button type="button" class="btn-secondary" data-offer-action="edit" data-offer-id="' + esc(offer.offer_id) + '">' + esc(t("products-cloud-edit", "Edit")) + '</button>' +
                    '<button type="button" class="btn-secondary" data-offer-action="preview" data-offer-id="' + esc(offer.offer_id) + '" data-revision="' + esc(offer.current_revision) + '">' + esc(t("products-cloud-preview", "Preview")) + '</button>' +
                    '<button type="button" class="btn-primary" data-offer-action="publish" data-offer-id="' + esc(offer.offer_id) + '" data-revision="' + esc(offer.current_revision) + '">' + esc(t("products-cloud-publish", "Publish")) + '</button>' +
                    '<button type="button" class="btn-danger" data-offer-action="retire" data-offer-id="' + esc(offer.offer_id) + '" data-revision="' + esc(offer.current_revision) + '">' + esc(t("products-cloud-retire", "Retire")) + '</button>' +
                '</div>' +
            '</article>';
        }).join("");
    }
    async function loadOffers() {
        const result = await api("/api/products/cloud-offers");
        if (!result.ok) { status(messageOf(result)); return; }
        state.offers = (result.data && result.data.offers) || [];
        renderOffers();
    }
    async function ensureLoaded() {
        if (state.loaded || state.loading) return;
        state.loading = true;
        const [products, lists] = await Promise.all([api("/api/products/items?seller_catalog=true&is_active=true"), api("/api/products/price-lists")]);
        state.loading = false;
        state.loaded = true;
        if (products.ok && Array.isArray(products.data)) state.products = products.data;
        if (lists.ok && Array.isArray(lists.data)) state.lists = lists.data;
        populateProducts();
        populateLists();
        await loadOffers();
    }
    function syncButtons() {
        const enabled = !!state.offerId;
        ["cloud-preview-btn", "cloud-publish-btn", "cloud-retire-btn"].forEach(function (id) {
            const button = byId(id);
            if (button) button.disabled = !enabled;
        });
    }
    function reveal(id) {
        const node = byId(id);
        if (!node || !isLive() || !belongs(node) || !node.getClientRects?.().length) return;
        node.focus({ preventScroll: true });
        node.scrollIntoView({ block: "nearest", inline: "nearest" });
    }
    function resetForm() {
        const form = byId("products-cloud-offer-form");
        if (form) {
            form.reset();
            form.querySelectorAll('[aria-invalid]').forEach(field => field.removeAttribute("aria-invalid"));
        }
        state.offerId = "";
        state.version = ""; state.dirty = false;
        state.expected = 0;
        state.previewKey = "";
        const hiddenId = byId("cloud-offer-id"); if (hiddenId) hiddenId.value = "";
        const hiddenRev = byId("cloud-expected-revision"); if (hiddenRev) hiddenRev.value = "";
        const trial = byId("cloud-trial-days"); if (trial) trial.value = "0";
        const tax = byId("cloud-tax-basis"); if (tax) tax.value = "exclusive";
        state.items = [];
        renderItemOptions();
        const preview = byId("products-cloud-preview"); if (preview) preview.innerHTML = "";
        syncButtons();
        reveal("cloud-offer-code");
    }
    function collectDraft() {
        return {
            offer_code: String((byId("cloud-offer-code") || {}).value || "").trim(),
            public_name: String((byId("cloud-public-name") || {}).value || "").trim(),
            public_benefits: byId("cloud-public-benefits").value.split("\n").map(line => line.trim()).filter(Boolean),
            sku: String((byId("cloud-sku") || {}).value || "").trim(),
            product_id: String((byId("cloud-product-id") || {}).value || ""),
            price_list_id: String((byId("cloud-price-list-id") || {}).value || ""),
            price_list_item_id: String((byId("cloud-price-list-item-id") || {}).value || ""),
            entitlement_plan: String((byId("cloud-entitlement-plan") || {}).value || "").trim(),
            period: String((byId("cloud-period") || {}).value || "monthly"),
            currency: String((byId("cloud-currency") || {}).value || "USD").trim().toUpperCase(),
            effective_from: isoDate((byId("cloud-effective-from") || {}).value),
            effective_until: isoDate((byId("cloud-effective-until") || {}).value),
            trial_days: Number((byId("cloud-trial-days") || {}).value || 0),
            trial_requires_payment_method: !!(byId("cloud-trial-payment") || {}).checked,
            included_allowances: splitValues((byId("cloud-included-allowances") || {}).value),
            allowed_addons: splitValues((byId("cloud-allowed-addons") || {}).value),
            fulfillment_mode: String((byId("cloud-fulfillment-mode") || {}).value || "provisioned"),
            tax_basis: String((byId("cloud-tax-basis") || {}).value || "exclusive").trim() || "exclusive"
        };
    }
    async function saveDraft(event) {
        if (event) event.preventDefault();
        const form = byId("products-cloud-offer-form");
        const missing = Array.from(form.querySelectorAll("[required]")).filter(field => !field.value.trim());
        form.querySelectorAll('[aria-invalid]').forEach(field => field.removeAttribute("aria-invalid"));
        missing.forEach(field => field.setAttribute("aria-invalid", "true"));
        const draft = collectDraft();
        if (!draft.offer_code || !draft.public_name || !draft.sku || !draft.product_id || !draft.price_list_id || !draft.price_list_item_id || !draft.entitlement_plan) {
            status(t("products-cloud-required", "Fill the required offer fields."));
            if (missing.length) reveal(missing[0].id);
            return;
        }
        const priceList = state.lists.find(function (list) { return String(list.id) === draft.price_list_id; });
        const priceItem = state.items.find(function (item) { return String(item.id) === draft.price_list_item_id; });
        if (!priceList || String(priceList.currency || "").toUpperCase() !== draft.currency ||
            !priceItem || (priceItem.product_id && String(priceItem.product_id) !== draft.product_id) ||
            toMinorAmount(priceItem.price, draft.currency) == null) {
            const listField = byId("cloud-price-list-id");
            const itemField = byId("cloud-price-list-item-id");
            if (!priceList || String(priceList.currency || "").toUpperCase() !== draft.currency) {
                if (listField) listField.setAttribute("aria-invalid", "true");
            } else if (itemField) itemField.setAttribute("aria-invalid", "true");
            status(t("products-cloud-required", "Fill the required offer fields."));
            reveal(!priceList || String(priceList.currency || "").toUpperCase() !== draft.currency ? "cloud-price-list-id" : "cloud-price-list-item-id");
            return;
        }
        if (!form.reportValidity()) return;
        const saved = JSON.stringify(draft);
        if (state.offerId) {
            draft.offer_id = state.offerId;
            draft.expected_revision = state.expected;
            draft.draft_version = state.version;
        }
        const result = await api("/api/products/cloud-offers", { method: "POST", body: draft });
        if (!result.ok) {
            status(messageOf(result));
            await loadOffers();
            return;
        }
        if (!isLive() || state.offerId !== (draft.offer_id || "")) return;
        state.offerId = result.data.offer_id || state.offerId;
        state.expected = Number(result.data.current_revision || 0);
        state.version = result.data.draft_version; state.dirty = saved !== JSON.stringify(collectDraft());
        state.previewKey = "";
        byId("products-cloud-preview").textContent = "";
        const hiddenId = byId("cloud-offer-id"); if (hiddenId) hiddenId.value = state.offerId;
        const hiddenRev = byId("cloud-expected-revision"); if (hiddenRev) hiddenRev.value = String(state.expected);
        syncButtons();
        status(t("products-cloud-saved", "Offer draft saved."));
        await loadOffers();
    }
    function renderPreview(data) {
        const box = byId("products-cloud-preview");
        if (!box) return;
        const overlaps = Array.isArray(data.overlaps) ? data.overlaps : [];
        const benefits = Array.isArray(data.public_benefits) ? data.public_benefits : [];
        box.innerHTML = '<output>' +
            '<strong>' + esc(t("products-cloud-preview-title", "Offer preview")) + '</strong>' +
            '<div>' + esc(data.offer_code) + ' · ' + esc(data.public_name) + '</div>' +
            '<div>' + esc(t("products-cloud-public-benefits", "Public benefits")) + ': ' + esc(benefits.join(" · ") || t("products-cloud-none", "None")) + '</div>' +
            '<div>' + esc(t("products-cloud-final-price", "Final price")) + ': ' + esc(formatMinorAmount(data.final_unit_amount_minor, data.currency)) + '</div>' +
            '<div>' + esc(t("products-cloud-period", "Billing period")) + ': ' + esc(data.period || "") + '</div>' +
            '<div>' + esc(t("products-cloud-tax-basis", "Tax basis")) + ': ' + esc(data.tax_basis) + ' · ' + esc(t("products-cloud-next-revision", "Next revision")) + ': ' + esc(data.next_revision) + '</div>' +
            '<div>' + esc(t("products-cloud-selling-branch", "Selling branch")) + ': ' + esc(data.selling_branch_id) + ' · ' + esc(t("products-cloud-customer-group", "Affected customer group")) + ': ' + esc(data.affected_customer_group || t("products-cloud-public", "Public")) + '</div>' +
            '<div>' + esc(t("products-cloud-effective-from", "Effective from")) + ': ' + esc(data.effective_from || "") + ' · ' + esc(t("products-cloud-effective-until", "Effective until")) + ': ' + esc(data.effective_until || t("products-cloud-open-ended", "Open ended")) + '</div>' +
            '<div>' + esc(t("products-cloud-overlaps", "Overlapping rules")) + ': ' + esc(overlaps.length ? overlaps.map(function (o) { return o.offer_code + " / " + o.other_offer_code + " (" + o.reason + ")"; }).join("; ") : t("products-cloud-no-overlaps", "None")) + '</div>' +
        '</output>';
    }
    async function previewOffer(offerId, expected = state.expected, version = state.version) {
        if (!offerId || (offerId === state.offerId && state.dirty)) { status(t("products-cloud-save-first", "Save the draft before previewing.")); return; }
        const result = await api("/api/products/cloud-offers/preview", { method: "POST", body: { offer_id: offerId, expected_revision: Number(expected), draft_version: version } });
        if (!result.ok) { status(messageOf(result)); return; }
        if (!isLive() || (offerId === state.offerId && (state.dirty || version !== state.version))) return;
        const refreshedVersion = result.data && result.data.draft_version;
        if (typeof refreshedVersion !== "string" || !refreshedVersion) {
            status(sourceConflict());
            await loadOffers();
            return;
        }
        const listedOffer = state.offers.find(entry => entry.offer_id === offerId);
        if (listedOffer && listedOffer.draft_version === version) listedOffer.draft_version = refreshedVersion;
        if (offerId === state.offerId && !state.dirty && state.version === version) {
            state.version = refreshedVersion;
        }
        renderPreview(result.data || {});
        state.previewKey = revisionKey(offerId, expected, refreshedVersion);
        renderOffers();
        reveal("products-cloud-preview");
        status(t("products-cloud-preview-ready", "Offer preview updated."));
    }
    async function publishOffer(offerId, expected, version = state.version) {
        if (!offerId || (offerId === state.offerId && state.dirty)) { status(t("products-cloud-save-first", "Save the draft before publishing.")); return; }
        const revision = Number.isFinite(Number(expected)) ? Number(expected) : state.expected;
        if (state.previewKey !== revisionKey(offerId, revision, version)) {
            status(t("products-cloud-preview-first", "Preview this saved revision before publishing."));
            return;
        }
        const offer = state.offers.find(entry => entry.offer_id === offerId);
        const offerName = (offer && (offer.public_name || offer.offer_code)) || (byId("cloud-public-name") || {}).value || offerId;
        const confirmText = t("products-cloud-publish-confirm", "Publish {offer} as revision {revision}? It will be available to Cloud customers.", { offer: offerName, revision: revision + 1 });
        if (typeof window.confirm !== "function" || !window.confirm(confirmText)) return;
        const result = await api("/api/products/cloud-offers/publish", { method: "POST", body: { offer_id: offerId, expected_revision: revision, draft_version: version } });
        if (!result.ok) {
            state.previewKey = "";
            status(messageOf(result));
            await loadOffers();
            return;
        }
        const publishedRevision = result.data.revision.revision;
        if (offerId === state.offerId && version === state.version) {
            state.expected = publishedRevision;
            state.previewKey = "";
            const hidden = byId("cloud-expected-revision"); if (hidden) hidden.value = String(state.expected);
        }
        status(t("products-cloud-published", "Published revision {revision}.", { revision: publishedRevision }));
        await loadOffers();
    }
    async function retireOffer(offerId, expected) {
        if (!offerId) return;
        const revision = Number.isFinite(Number(expected)) ? Number(expected) : state.expected;
        const offer = state.offers.find(entry => entry.offer_id === offerId);
        const offerName = (offer && (offer.public_name || offer.offer_code)) || offerId;
        const confirmText = t("products-cloud-retire-confirm", "Retire {offer}? New Cloud customers will no longer be able to select it.", { offer: offerName });
        if (typeof window.confirm !== "function" || !window.confirm(confirmText)) return;
        const result = await api("/api/products/cloud-offers/retire", { method: "POST", body: { offer_id: offerId, expected_revision: revision } });
        if (!result.ok) { status(messageOf(result)); await loadOffers(); return; }
        status(t("products-cloud-retired", "Offer retired."));
        await loadOffers();
    }
    async function editOffer(offerId) {
        const result = await api("/api/products/cloud-offers/" + encodeURIComponent(offerId));
        if (!result.ok) { status(messageOf(result)); return; }
        const draft = result.data && result.data.draft || {};
        await ensureLoaded();
        state.offerId = result.data.offer_id || offerId;
        state.expected = Number(result.data.current_revision || 0);
        state.version = result.data.draft_version; state.dirty = false;
        state.previewKey = "";
        byId("products-cloud-preview").textContent = "";
        const set = function (id, value) { const node = byId(id); if (node) node.value = value == null ? "" : value; };
        const check = function (id, value) { const node = byId(id); if (node) node.checked = !!value; };
        set("cloud-offer-id", state.offerId);
        set("cloud-expected-revision", state.expected);
        set("cloud-offer-code", draft.offer_code || "");
        set("cloud-public-name", draft.public_name || "");
        set("cloud-sku", draft.sku || "");
        set("cloud-product-id", draft.product_id || "");
        set("cloud-price-list-id", draft.price_list_id || "");
        set("cloud-entitlement-plan", draft.entitlement_plan || "");
        set("cloud-period", draft.period || "monthly");
        set("cloud-currency", String(draft.currency || "USD").toUpperCase());
        set("cloud-fulfillment-mode", draft.fulfillment_mode || "provisioned");
        set("cloud-effective-from", toLocalInput(draft.effective_from));
        set("cloud-effective-until", toLocalInput(draft.effective_until));
        set("cloud-trial-days", draft.trial_days == null ? 0 : draft.trial_days);
        check("cloud-trial-payment", draft.trial_requires_payment_method);
        set("cloud-tax-basis", draft.tax_basis || "exclusive");
        set("cloud-public-benefits", stringList(draft.public_benefits));
        set("cloud-included-allowances", stringList(draft.included_allowances));
        set("cloud-allowed-addons", stringList(draft.allowed_addons));
        await loadItemsForList(draft.price_list_id || "");
        set("cloud-product-id", draft.product_id || "");
        renderItemOptions();
        set("cloud-price-list-item-id", draft.price_list_item_id || "");
        syncButtons();
        status(t("products-cloud-loaded", "Offer loaded for editing."));
        reveal("cloud-offer-code");
    }
    async function handleListAction(button) {
        const action = button.dataset.offerAction;
        const offerId = button.dataset.offerId;
        const offer = state.offers.find(entry => entry.offer_id === offerId);
        if (!offer) return;
        if (action !== "edit" && offerId === state.offerId && offer.draft_version !== state.version) {
            status(sourceConflict());
            return;
        }
        if (action === "edit") await editOffer(offerId);
        else if (action === "preview") await previewOffer(offerId, button.dataset.revision, offer.draft_version);
        else if (action === "publish") await publishOffer(offerId, button.dataset.revision, offer.draft_version);
        else if (action === "retire") await retireOffer(offerId, button.dataset.revision);
    }
    function bind() {
        listen(root, "input", function (event) {
            const field = event.target;
            if (!field.closest?.("#products-cloud-offer-form")) return;
            state.dirty = true;
            state.previewKey = "";
            byId("products-cloud-preview").textContent = "";
            if (field.value.trim()) field.removeAttribute("aria-invalid");
        });
        listen(root, "click", function (event) {
            if (!isLive()) return;
            const target = event.target;
            if (!target || !target.closest) return;
            if (target.closest(".products-tab[data-view='cloud']")) { ensureLoaded(); return; }
            const newBtn = target.closest("#products-cloud-new-btn");
            if (newBtn && belongs(newBtn)) { resetForm(); status(t("products-cloud-new-ready", "New offer draft ready.")); return; }
            const actionBtn = target.closest("[data-offer-action]");
            if (actionBtn && belongs(actionBtn)) { handleListAction(actionBtn); return; }
            const resetBtn = target.closest("#cloud-reset-btn");
            if (resetBtn && belongs(resetBtn)) resetForm();
            if (target.closest("#cloud-preview-btn")) previewOffer(state.offerId);
            else if (target.closest("#cloud-publish-btn")) publishOffer(state.offerId, state.expected);
            else if (target.closest("#cloud-retire-btn")) retireOffer(state.offerId, state.expected);
        });
        listen(root, "submit", function (event) {
            if (!isLive()) return;
            const form = event.target && event.target.closest ? event.target.closest("#products-cloud-offer-form") : null;
            if (!form || !belongs(form)) return;
            saveDraft(event);
        });
        listen(root, "change", function (event) {
            if (!isLive()) return;
            const target = event.target;
            if (!target || !target.closest || !belongs(target)) return;
            if (target.id === "cloud-price-list-id") {
                const selected = target.options[target.selectedIndex];
                const currency = selected && selected.dataset ? selected.dataset.currency : "";
                const select = byId("cloud-currency");
                if (select && currency) {
                    if (!Array.prototype.some.call(select.options, function (o) { return o.value === currency; })) {
                        const option = document.createElement("option");
                        option.value = currency; option.textContent = currency;
                        select.appendChild(option);
                    }
                    select.value = currency;
                }
                loadItemsForList(target.value);
            } else if (target.id === "cloud-product-id") {
                renderItemOptions();
            } else if (target.id === "cloud-price-list-item-id") {
                const selected = target.options[target.selectedIndex];
                const productId = selected && selected.dataset ? selected.dataset.productId : "";
                const productSelect = byId("cloud-product-id");
                if (productSelect && productId && productSelect.value !== productId) {
                    productSelect.value = productId;
                    renderItemOptions();
                    target.value = selected.value;
                }
            }
        });
    }
    function dispose() {
        if (disposed) return;
        disposed = true;
        rootListeners.splice(0).reverse().forEach(function (entry) {
            try { entry.target.removeEventListener(entry.type, entry.handler); } catch (_) { /* ignore */ }
        });
        if (root) root.__gbProductsCloudDispose = null;
    }
    root.__gbProductsCloudDispose = dispose;
    if (helpers.registerDispose) helpers.registerDispose(root, dispose);
    bind();
    if (window.i18n && window.i18n.translatePage) window.i18n.translatePage();
})();
