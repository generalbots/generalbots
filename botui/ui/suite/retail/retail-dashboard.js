"use strict";

/*
 * #3674 — dashboard cards. Empty/denied cards go through the Retail state
 * adapter so they share the suite markup with the tables.
 */
(function (global) {
    function kindOf(ctx, row) {
        if (typeof ctx.classify === "function") return ctx.classify(row);
        if (global.GBRetailMetrics && global.GBRetailMetrics.classify) return global.GBRetailMetrics.classify(row);
        var availability = String(row && row.availability || "").toLowerCase();
        if (availability === "unavailable") return "unknown";
        var available = ctx.finite(row && row.available);
        var minimum = ctx.finite(row && row.min);
        if (availability === "unlimited" || (available !== null && available < 0)) return "ok";
        if (available === null || minimum === null) return "unknown";
        return available <= minimum ? "low" : "ok";
    }

    function stockRow(ctx, row, kind) {
        var sku = ctx.stockSku(row);
        var branchKey = ctx.stockBranch(row);
        var branchName = row.branch_name || row.branch || branchKey;
        var subject = (row.product || row.sku || sku);
        if (row.sku) subject += " (" + row.sku + ")";
        if (branchName) subject += " · " + branchName;
        var available = ctx.finite(row && row.available);
        var unlimited = String(row && row.availability || "").toLowerCase() === "unlimited" ||
            (available !== null && available < 0);
        var value = kind === "unknown"
            ? ctx.label("retail-stock-reading-missing", "Reading missing")
            : unlimited
                ? ctx.label("retail-stock-unlimited", "Unlimited")
                : String(row.available) + " " + ctx.label("retail-left-suffix", "left");
        return '<button type="button" class="retail-list-row retail-alert-link" data-retail-stock-link="' +
            ctx.esc(sku) + '" data-retail-stock-branch="' + ctx.esc(branchKey) +
            '" data-retail-stock-product="' + ctx.esc(String(row.product || "")) + '">' +
            "<span>" + ctx.esc(subject) + "</span>" +
            '<span class="retail-list-value retail-alert">' + ctx.esc(value) + "</span>" +
            '<span class="sr-only">' + ctx.esc(ctx.label("retail-alert-link", "Open inventory row")) +
            "</span></button>";
    }

    function stockSummary(ctx, assessment) {
        var text;
        if (assessment.unknown === assessment.total) {
            text = ctx.label("retail-stock-none-assessed", "No stock reading could be assessed");
        } else if (assessment.low > 0 && assessment.unknown > 0) {
            text = ctx.label("retail-stock-mixed", "{low} low · {unknown} unverified",
                { low: assessment.low, unknown: assessment.unknown });
        } else {
            text = ctx.label("retail-stock-unverified", "Stock readings to verify: {count}",
                { count: assessment.unknown });
        }
        return '<div class="retail-list-row retail-alert-summary"><span>' + ctx.esc(text) +
            '</span><span class="retail-list-value retail-alert">' +
            ctx.esc(String(assessment.unknown)) + "</span></div>";
    }

    function stockAlerts(host, ctx, assessment) {
        var lows = ctx.stock.filter(function (row) { return kindOf(ctx, row) === "low"; }).slice(0, 5);
        var unknowns = ctx.stock.filter(function (row) { return kindOf(ctx, row) === "unknown"; }).slice(0, 5);
        var html = assessment.unknown > 0 ? stockSummary(ctx, assessment) : "";
        html += lows.map(function (row) { return stockRow(ctx, row, "low"); }).join("");
        html += unknowns.map(function (row) { return stockRow(ctx, row, "unknown"); }).join("");
        host.innerHTML = html;
    }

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
            var assessment = ctx.assessment;
            if (!assessment && global.GBRetailMetrics && global.GBRetailMetrics.stockAssessment) {
                assessment = global.GBRetailMetrics.stockAssessment(ctx.stock, state.stockLoaded === true);
            }
            if (state.branchDenied) ctx.states.denied(saEl, reload.stock, "list");
            else if (state.stockDenied) ctx.states.error(saEl, reload.stock, "list", {
                errorTitleKey: "error-permission-denied",
                errorTitleFallback: "You don't have permission to perform this action.",
            });
            else if (state.stockError) ctx.states.error(saEl, reload.stock, "list");
            else if (!assessment || assessment.state === "unloaded") ctx.states.loading(saEl, "list");
            else if (assessment.state === "empty") ctx.states.empty(saEl, {
                titleKey: "retail-no-stock",
                titleFallback: "No stock entries for this branch and period.",
            });
            else if (assessment.state === "healthy") ctx.states.empty(saEl, {
                titleKey: "retail-no-alerts",
                titleFallback: "All stock OK",
            });
            else stockAlerts(saEl, ctx, assessment);
        }
    }

    global.GBRetailDashboard = { render: render };
})(typeof window !== "undefined" ? window : this);
