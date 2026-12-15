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

        renderStockAlerts(document.getElementById("stock-alerts"), ctx);
    }

    function renderStockAlerts(host, ctx) {
        if (!host) return;
        var state = ctx.state;
        var inventory = ctx.inventory;
        if (state.branchDenied || state.stockDenied) {
            ctx.states.denied(host, state.branchDenied ? ctx.reload.branches : ctx.reload.stock, "list");
        } else if (state.branchesError || state.stockError) {
            ctx.states.error(host, state.branchesError ? ctx.reload.branches : ctx.reload.stock, "list");
        } else if (!state.stockLoaded || !inventory) {
            ctx.states.loading(host, "list");
        } else if (inventory.readings.length === 0) {
            ctx.states.empty(host, {
                titleKey: "retail-no-stock",
                titleFallback: "No stock entries for this branch and period.",
            });
        } else if (inventory.low === 0 && inventory.unverified === 0) {
            ctx.states.empty(host, {
                titleKey: "retail-no-alerts",
                titleFallback: "All stock OK",
            });
        } else {
            var heading = inventory.low === null
                ? ctx.label("retail-stock-none-assessed", "No SKUs could be assessed.")
                : ctx.label("retail-stock-known-low", "Known low stock: {count}", { count: inventory.low });
            var verification = ctx.label("retail-stock-unverified-count",
                "Need verification: {count}", { count: inventory.unverified });
            host.innerHTML = '<p class="retail-stock-summary" role="status" aria-live="polite">' +
                ctx.esc(heading) + (inventory.unverified ? " · " + ctx.esc(verification) : "") + "</p>" +
                inventory.readings.filter(function (reading) { return reading.status !== "ok"; })
                    .map(function (reading) { return stockAlert(reading, ctx); }).join("");
        }
    }

    function stockAlert(reading, ctx) {
        var row = reading.row;
        var sku = ctx.stockSku(row);
        var branch = ctx.stockBranch(row);
        var title = row.product && sku ? row.product + " (" + sku + ")" : row.product || sku || "—";
        var branchText = row.branch_name || (branch ? ctx.branchLabel(branch) : ctx.label("label-unknown", "Unknown"));
        var status = reading.status === "unknown"
            ? ctx.label("retail-stock-verify", "Verify reading")
            : String(reading.available) + " " + ctx.label("retail-left-suffix", "left");
        return '<button type="button" class="retail-list-row retail-alert-link" data-retail-stock-link="' +
            ctx.esc(sku) + '" data-retail-stock-branch="' + ctx.esc(branch) +
            '" data-retail-stock-index="' + reading.index + '">' +
            '<span><span>' + ctx.esc(title) + '</span><span class="retail-alert-branch">' +
            ctx.esc(branchText) + "</span></span>" +
            '<span class="retail-list-value retail-alert">' + ctx.esc(status) + "</span>" +
            '<span class="sr-only">' + ctx.esc(ctx.label("retail-alert-link", "Open inventory row")) +
            "</span></button>";
    }

    function stockRows(readings, ctx) {
        var labels = {
            unknown: ctx.label("retail-stock-verify", "Verify reading"),
            out: ctx.label("retail-stock-out", "Out of stock"),
            low: ctx.label("retail-stock-low", "Low stock"),
            in: ctx.label("retail-stock-in", "In stock"),
        };
        return readings.map(function (reading) {
            var row = reading.row;
            var status = reading.status === "unknown" ? "unknown"
                : reading.status === "ok" ? "in"
                : reading.available <= 0 ? "out" : "low";
            var cells = [row.sku, row.product, row.branch_name || ctx.stockBranch(row), row.on_hand, row.reserved,
                reading.available === null ? "—" : reading.available, reading.minimum === null ? "—" : reading.minimum];
            var subject = row.product_id || row.sku || row.id || "";
            return '<tr data-retail-sku="' + ctx.esc(row.sku || "") + '" data-retail-key="' +
                ctx.esc(ctx.stockSku(row)) + '" data-retail-product="' + ctx.esc(row.product || "") +
                '" data-retail-branch="' + ctx.esc(ctx.stockBranch(row)) + '" data-retail-stock-index="' + reading.index + '">' +
                cells.map(function (value) { return "<td>" + ctx.esc(value == null ? "" : value) + "</td>"; }).join("") +
                '<td><span class="retail-badge ' + status + '">' + ctx.esc(labels[status]) + "</span></td>" +
                '<td><button class="retail-btn" type="button" data-retail-goal="' + ctx.esc(subject) + '">' +
                ctx.esc(ctx.goalLabel) + "</button></td></tr>";
        }).join("");
    }

    global.GBRetailDashboard = { render: render, stockRows: stockRows };
})(typeof window !== "undefined" ? window : this);
