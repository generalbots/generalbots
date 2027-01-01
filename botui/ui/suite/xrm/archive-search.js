"use strict";
(function () {
    if (customElements.get("gb-xrm-archive")) return;
    const t = (key, fallback) => window.gbT?.(key, fallback) || fallback;
    function node(tag, text) {
        const item = document.createElement(tag);
        item.textContent = text;
        return item;
    }
    class Archive extends HTMLElement {
        disconnectedCallback() {
            this.clearSearch?.();
        }

        connectedCallback() {
            if (this.firstElementChild) return;
            const details = document.createElement("details");
            const heading = t("xrm-historical-heading", "Historical proposals & contracts");
            const form = document.createElement("form");
            const query = document.createElement("input");
            query.type = "search";
            query.className = "gb-input";
            query.maxLength = 300;
            query.required = true;
            query.setAttribute("aria-label", heading);
            query.placeholder = t("xrm-search-placeholder-deals", "Search deals, accounts...");
            const submit = node("button", t("xrm-archive-search", "Search archive"));
            submit.className = "btn-secondary";
            submit.type = "submit";
            const result = document.createElement("div");
            result.setAttribute("aria-live", "polite");
            form.append(query, submit);
            details.append(node("summary", this.closest("#xrm-historical-view")
                ? t("xrm-archive-search", "Search archive") : heading), form, result);
            this.append(details);
            let active;
            const invalidate = () => {
                active?.abort();
                active = undefined;
                result.replaceChildren();
            };
            this.clearSearch = () => {
                invalidate();
                query.value = "";
                details.open = false;
            };
            query.addEventListener("input", invalidate);
            form.addEventListener("submit", async event => {
                event.preventDefault();
                event.stopPropagation();
                invalidate();
                if (!this.isConnected || !query.value.trim()) return;
                const controller = new AbortController();
                active = controller;
                result.textContent = t("xrm-loading", "Loading…");
                try {
                    const headers = {"Content-Type":"application/json"};
                    const csrf = document.cookie.match(/(?:^|;\s*)csrf_token=([^;]+)/);
                    if (csrf) headers["X-CSRF-Token"] = decodeURIComponent(csrf[1]);
                    const response = await fetch("/api/xrm/historical/search", {
                        method: "POST", credentials: "same-origin", headers,
                        body: JSON.stringify({query: query.value.trim()}), signal: controller.signal
                    });
                    if (!response.ok) throw new Error("HTTP " + response.status);
                    const rows = await response.json();
                    if (active !== controller) return;
                    result.replaceChildren();
                    if (!rows.length) result.textContent = t("xrm-archive-empty", "No matching documents.");
                    for (const row of rows) {
                        const article = document.createElement("article");
                        article.append(node("strong", row.title), node("p", row.summary),
                            node("cite", row.path), node("p", "XRM · " + row.deal_id));
                        result.append(article);
                    }
                } catch (error) {
                    if (active === controller && !controller.signal.aborted) {
                        result.textContent = t("error-unknown", "An unknown error occurred.");
                    }
                }
            });
        }
    }
    customElements.define("gb-xrm-archive", Archive);
})();
