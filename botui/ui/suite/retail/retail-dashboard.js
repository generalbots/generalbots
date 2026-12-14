"use strict";

/*
 * #3674 — dashboard cards. Empty/denied cards go through the Retail state
 * adapter so they share the suite markup with the tables.
 */
(function (global) {
    function render(ctx) {
        var state = ctx.state;
        var reload = ctx.reload;
        var tpEl = document.getElementById("top-products-list");
        if (tpEl) {
            if (!state.topProducts || state.topProducts.length === 0) {
                if (state.topProductsError) ctx.states.error(tpEl, reload.topProducts, "list");
                else ctx.states.empty(tpEl, {
                    titleKey: "retail-no-top-products",
                    titleFallback: "No top products for this branch and period.",
                });
            } else {
                tpEl.innerHTML = state.topProducts.slice(0, 5).map(function (p) {
                    return '<div class="retail-list-row"><span>' + ctx.esc(p.name || "") +
                        '</span><span class="retail-list-value">' + ctx.esc(ctx.money(p.revenue)) +
                        "</span></div>";
                }).join("");
            }
        }

        var bpEl = document.getElementById("branch-performance");
        if (bpEl) {
            if (!ctx.branches.length) {
                if (state.branchDenied) ctx.states.denied(bpEl, reload.branches, "list");
                else if (state.branchesError) ctx.states.error(bpEl, reload.branches, "list");
                else ctx.states.empty(bpEl, {
                    titleKey: "retail-branches-empty",
                    titleFallback: "No authorized branches",
                });
            } else {
                bpEl.innerHTML = ctx.branches.map(function (b) {
                    return '<div class="retail-list-row"><span>' + ctx.esc(b.name || "") +
                        '</span><span class="retail-list-value">' + ctx.esc(ctx.money(b.stock_value)) +
                        "</span></div>";
                }).join("");
            }
        }

        var saEl = document.getElementById("stock-alerts");
        if (saEl) {
            var lowStock = ctx.stock.filter(function (s) {
                var available = ctx.finite(s.available);
                var minimum = ctx.finite(s.min);
                return available !== null && minimum !== null && available <= minimum;
            });
            if (lowStock.length === 0) {
                if (state.branchDenied) ctx.states.denied(saEl, reload.stock, "list");
                else if (state.stockError) ctx.states.error(saEl, reload.stock, "list");
                else ctx.states.empty(saEl, {
                    titleKey: "retail-no-alerts",
                    titleFallback: "All stock OK",
                });
            } else {
                saEl.innerHTML = lowStock.slice(0, 5).map(function (s) {
                    var sku = ctx.stockSku(s);
                    var branch = ctx.stockBranch(s);
                    return '<button type="button" class="retail-list-row retail-alert-link" data-retail-stock-link="' +
                        ctx.esc(sku) + '" data-retail-stock-branch="' + ctx.esc(branch) +
                        '" data-retail-stock-product="' + ctx.esc(String(s.product || "")) + '">' +
                        "<span>" + ctx.esc(s.product || "") + " (" + ctx.esc(s.sku || "") + ")</span>" +
                        '<span class="retail-list-value retail-alert">' + ctx.esc(String(s.available || 0)) +
                        " " + ctx.esc(ctx.label("retail-left-suffix", "left")) + "</span>" +
                        '<span class="sr-only">' + ctx.esc(ctx.label("retail-alert-link", "Open inventory row")) +
                        "</span></button>";
                }).join("");
            }
        }
    }

    global.GBRetailDashboard = { render: render };
})(typeof window !== "undefined" ? window : this);
