/* AI subscription visibility renderer. Receives only the safe usage summary. */
(function (root) {
  "use strict";

  function escapeHtml(value) {
    return String(value == null ? "" : value).replace(/[&<>"']/g, function (char) {
      return ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[char];
    });
  }

  function render(summary, translate) {
    var t = translate || function (_key, fallback) { return fallback; };
    if (!summary || typeof summary !== "object") {
      return '<p class="ai-usage-unavailable" role="status" aria-live="polite">' +
        escapeHtml(t("cloud-ai-usage-unavailable", "AI subscription usage is unavailable.")) + "</p>";
    }
    var mode = summary.allowance_mode;
    var limit = Number(summary.included_units);
    var used = Math.max(0, Number(summary.used_included_units) || 0);
    var remaining = Math.max(0, Number(summary.total_remaining_units) || 0);
    var meter = "";
    if (mode === "limited" && Number.isFinite(limit) && limit > 0) {
      var meterLimit = Math.max(1, limit);
      var meterUsed = Math.min(meterLimit, used);
      meter = '<meter min="0" max="' + meterLimit + '" value="' + meterUsed + '" aria-label="' +
        escapeHtml(t("cloud-ai-allowance-meter", "Included AI usage")) + '"></meter>';
    }
    var allowance = mode === "unlimited" && summary.unlimited_advertised === true
      ? t("cloud-ai-unlimited", "Unlimited included usage")
      : mode === "limited" && Number.isFinite(limit) && limit > 0
        ? t("cloud-ai-units-remaining", "{units} units remaining", { units: remaining })
        : mode === "limited" && limit === 0
          ? t("cloud-ai-zero-allowance", "No included units")
          : t("cloud-ai-allowance-unknown", "Allowance not available");
    var charge = summary.next_use_charge && summary.next_use_charge.kind || "unknown";
    var chargeLabels = {
      included: t("cloud-ai-next-included", "Next use: included"),
      prepaid: t("cloud-ai-next-prepaid", "Next use: prepaid credits"),
      overage: t("cloud-ai-next-overage", "Next use: paid overage"),
      overage_requires_consent: t("cloud-ai-next-consent", "Next use: overage requires consent"),
      blocked: t("cloud-ai-next-blocked", "Next use: blocked"),
      byok: t("cloud-ai-next-byok", "Next use: your provider key (BYOK)")
    };
    var ownership = summary.key_ownership === "byok"
      ? t("cloud-ai-key-byok", "Your provider key (BYOK)")
      : summary.key_ownership === "provider_paid"
        ? t("cloud-ai-key-provider", "Provider-funded inference")
        : t("cloud-ai-key-platform", "Platform-funded inference");
    var provider = escapeHtml(summary.provider_name || summary.provider_org_id || t("cloud-ai-provider-unknown", "Provider unavailable"));
    var asOf = escapeHtml(summary.as_of || t("cloud-ai-as-of-unknown", "Unavailable"));
    var reset = escapeHtml(summary.period_end || t("cloud-ai-reset-unknown", "Unavailable"));
    var hardCap = Number.isFinite(Number(summary.hard_cap_units)) && summary.hard_cap_units !== null
      ? t("cloud-ai-hard-cap-value", "{units} units per period", { units: Number(summary.hard_cap_units) })
      : t("cloud-ai-hard-cap-none", "No hard cap reported");
    return '<section class="ai-usage-summary" aria-label="' + escapeHtml(t("cloud-ai-usage-title", "AI usage")) + '">' +
      '<p><strong>' + escapeHtml(t("cloud-ai-allowance-label", "Allowance")) + ':</strong> ' + escapeHtml(allowance) + '</p>' + meter +
      '<p><strong>' + escapeHtml(t("cloud-ai-provider-label", "Provider")) + ':</strong> ' + provider + '</p>' +
      '<p><strong>' + escapeHtml(t("cloud-ai-key-label", "Who pays for inference")) + ':</strong> ' + escapeHtml(ownership) + '</p>' +
      '<p><strong>' + escapeHtml(t("cloud-ai-charge-label", "Charge status")) + ':</strong> ' + escapeHtml(chargeLabels[charge] || t("cloud-ai-charge-unknown", "Next use charge unavailable")) + '</p>' +
      '<p><strong>' + escapeHtml(t("cloud-ai-reset-label", "Reset")) + ':</strong> ' + reset + '</p>' +
      '<p><strong>' + escapeHtml(t("cloud-ai-as-of-label", "As of")) + ':</strong> ' + asOf + '</p>' +
      '<p><strong>' + escapeHtml(t("cloud-ai-hard-cap-label", "Spending cap")) + ':</strong> ' + escapeHtml(hardCap) + '</p>' +
      '<p><strong>' + escapeHtml(t("cloud-ai-topup-review-label", "Top-up review pending")) + ':</strong> ' + escapeHtml(summary.topup_review_pending_units || 0) + '</p>' +
      '</section>';
  }

  function renderSubscriptions(subscriptions, selectedId, translate) {
    var t = translate || function (_key, fallback) { return fallback; };
    var rows = Array.isArray(subscriptions) ? subscriptions : [];
    if (!rows.length) {
      return '<p role="status" aria-live="polite">' +
        escapeHtml(t("cloud-ai-no-subscriptions", "No active AI subscriptions were found.")) + "</p>";
    }
    var options = rows.map(function (item) {
      var id = String(item && item.id || "");
      var label = item && (item.offer_name || item.sku || item.bot_name) || id;
      return '<option value="' + escapeHtml(id) + '"' + (id === selectedId ? " selected" : "") + '>' +
        escapeHtml(label) + "</option>";
    }).join("");
    return '<label class="ai-subscription-picker"><span>' +
      escapeHtml(t("cloud-ai-subscription-label", "AI subscription")) +
      '</span><select id="ai-subscription-picker">' + options + '</select></label>';
  }

  root.CloudAiUsage = { render: render, renderSubscriptions: renderSubscriptions };
})(typeof window !== "undefined" ? window : globalThis);
