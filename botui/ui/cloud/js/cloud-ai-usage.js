/* #4240 — customer-scoped, read-only AI subscription usage loader. */
(function (root, factory) {
  'use strict';
  var api = factory();
  if (typeof module === 'object' && module.exports) module.exports = api;
  if (root) root.CloudAiUsage = api;
})(typeof window !== 'undefined' ? window : null, function () {
  'use strict';

  var UUID = /^[0-9a-f]{8}-[0-9a-f]{4}-[1-8][0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/i;
  var OWNERSHIP = ['byok', 'provider_paid', 'platform_fee'];
  var ALLOWANCE = ['limited', 'unlimited', 'unknown'];
  var STATUS = ['active', 'past_due', 'canceled'];
  var CHARGE = ['included', 'prepaid', 'overage', 'overage_requires_consent', 'blocked', 'byok'];

  function uuid(value) { return typeof value === 'string' && UUID.test(value); }
  function count(value) { return Number.isSafeInteger(value) && value >= 0; }
  function nullableCount(value) { return value === null || count(value); }
  function currency(value) { return typeof value === 'string' && /^[a-z]{3}$/i.test(value); }
  function timestamp(value) {
    return typeof value === 'string' && /^\d{4}-\d\d-\d\dT.*(?:Z|[+-]\d\d:\d\d)$/.test(value) && Number.isFinite(Date.parse(value));
  }

  function validCharge(charge) {
    if (!charge || typeof charge !== 'object' || !CHARGE.includes(charge.kind)) return false;
    if (charge.kind === 'overage' || charge.kind === 'overage_requires_consent') {
      return count(charge.kind === 'overage' ? charge.micros : charge.quoted_micros) && currency(charge.currency);
    }
    if (charge.kind === 'blocked') return typeof charge.reason === 'string' && charge.reason.length > 0;
    if (charge.kind === 'byok') return count(charge.platform_fee_micros) && currency(charge.currency);
    return true;
  }

  function validUsage(id, usage) {
    if (!usage || typeof usage !== 'object' || Array.isArray(usage)) return false;
    if (!uuid(id) || usage.subscription_id !== id) return false;
    if (![usage.customer_org_id, usage.seller_org_id, usage.provider_org_id, usage.bot_id,
      usage.offer_id, usage.rate_revision_id].every(uuid)) return false;
    if (typeof usage.sku !== 'string' || !usage.sku.trim() || !STATUS.includes(usage.status)) return false;
    if (!timestamp(usage.as_of) || !timestamp(usage.period_start) || !timestamp(usage.period_end) ||
      Date.parse(usage.period_end) <= Date.parse(usage.period_start)) return false;
    if (typeof usage.reset_timezone !== 'string' || !usage.reset_timezone || !ALLOWANCE.includes(usage.allowance_mode)) return false;
    if (!nullableCount(usage.included_units) || !nullableCount(usage.hard_cap_units) ||
      !nullableCount(usage.hard_cap_remaining_units) || !nullableCount(usage.overage_rate_micros_per_unit)) return false;
    if ((usage.hard_cap_units === null) !== (usage.hard_cap_remaining_units === null)) return false;
    if (usage.hard_cap_units !== null && usage.hard_cap_remaining_units > usage.hard_cap_units) return false;
    if (![usage.used_included_units, usage.remaining_included_units, usage.prepaid_remaining_units,
      usage.total_remaining_units, usage.platform_fee_micros_per_unit, usage.topup_review_pending_units].every(count)) return false;
    if (typeof usage.unlimited_advertised !== 'boolean' || typeof usage.overage_consented !== 'boolean' ||
      typeof usage.provider_can_view_prompts !== 'boolean' || usage.provider_can_view_prompts !== false) return false;
    if (!currency(usage.currency) || !OWNERSHIP.includes(usage.key_ownership) || !validCharge(usage.next_use_charge)) return false;
    if (usage.allowance_meter !== null) {
      var meter = usage.allowance_meter;
      if (!meter || !count(meter.limit_units) || !count(meter.used_units) || !count(meter.remaining_units) ||
        meter.used_units + meter.remaining_units !== meter.limit_units) return false;
    }
    return true;
  }

  async function getJson(fetcher, path, token) {
    var headers = {};
    if (token) headers.Authorization = 'Bearer ' + token;
    var response = await fetcher(path, { method: 'GET', credentials: 'same-origin', headers: headers });
    if (!response || !response.ok) throw new Error('unavailable');
    return response.json();
  }

  async function load(fetcher, token, parallelism) {
    var ids;
    try { ids = await getJson(fetcher, '/api/cloud/ai/subscriptions/mine', token); }
    catch (_) { return { state: 'unavailable', items: [] }; }
    if (!Array.isArray(ids) || ids.some(function (id) { return !uuid(id); }) || new Set(ids).size !== ids.length) {
      return { state: 'unavailable', items: [] };
    }
    if (!ids.length) return { state: 'empty', items: [] };
    var items = new Array(ids.length);
    var cursor = 0;
    var limit = Math.max(1, Math.min(4, Number.isSafeInteger(parallelism) ? parallelism : 4));
    async function worker() {
      while (true) {
        var index = cursor++;
        if (index >= ids.length) return;
        var id = ids[index];
        try {
          var usage = await getJson(fetcher, '/api/cloud/ai/subscriptions/' + encodeURIComponent(id) + '/usage', token);
          items[index] = validUsage(id, usage) ? { state: 'ready', id: id, usage: usage } : { state: 'unavailable', id: id };
        } catch (_) { items[index] = { state: 'unavailable', id: id }; }
      }
    }
    await Promise.all(Array.from({ length: Math.min(limit, ids.length) }, worker));
    return { state: 'ready', items: items };
  }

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
    var meter = mode === "limited" && Number.isFinite(limit) && limit > 0
      ? '<meter min="0" max="' + limit + '" value="' + Math.min(limit, used) + '" aria-label="' +
        escapeHtml(t("cloud-ai-allowance-meter", "Included AI usage")) + '"></meter>' : "";
    var allowance = mode === "unlimited" && summary.unlimited_advertised === true
      ? t("cloud-ai-unlimited", "Unlimited included usage")
      : mode === "limited" && Number.isFinite(limit) && limit > 0
        ? t("cloud-ai-units-remaining", "{units} units remaining", { units: remaining })
        : mode === "limited" && limit === 0 ? t("cloud-ai-zero-allowance", "No included units")
          : t("cloud-ai-allowance-unknown", "Allowance not available");
    var charge = summary.next_use_charge && summary.next_use_charge.kind || "unknown";
    var charges = {
      included: t("cloud-ai-next-included", "Next use: included"),
      prepaid: t("cloud-ai-next-prepaid", "Next use: prepaid credits"),
      overage: t("cloud-ai-next-overage", "Next use: paid overage"),
      overage_requires_consent: t("cloud-ai-next-consent", "Next use: overage requires consent"),
      blocked: t("cloud-ai-next-blocked", "Next use: blocked"),
      byok: t("cloud-ai-next-byok", "Next use: your provider key (BYOK)")
    };
    var ownership = summary.key_ownership === "byok" ? t("cloud-ai-key-byok", "Your provider key (BYOK)")
      : summary.key_ownership === "provider_paid" ? t("cloud-ai-key-provider", "Provider-funded inference")
        : t("cloud-ai-key-platform", "Platform-funded inference");
    function safe(value, fallback) { return escapeHtml(value || fallback); }
    var asOf = escapeHtml(summary.as_of || t("cloud-ai-as-of-unknown", "Unavailable"));
    var reset = escapeHtml(summary.period_end || t("cloud-ai-reset-unknown", "Unavailable"));
    var hardCap = Number.isFinite(Number(summary.hard_cap_units)) && summary.hard_cap_units !== null
      ? t("cloud-ai-hard-cap-value", "{units} units per period", { units: Number(summary.hard_cap_units) })
      : t("cloud-ai-hard-cap-none", "No hard cap reported");
    return '<section class="ai-usage-summary" aria-label="' + escapeHtml(t("cloud-ai-usage-title", "AI usage")) + '">' +
      '<p><strong>' + escapeHtml(t("cloud-ai-allowance-label", "Allowance")) + ':</strong> ' + escapeHtml(allowance) + '</p>' + meter +
      '<p><strong>' + escapeHtml(t("cloud-ai-provider-label", "Provider")) + ':</strong> ' + safe(summary.provider_name || summary.provider_org_id, t("cloud-ai-provider-unknown", "Provider unavailable")) + '</p>' +
      '<p><strong>' + escapeHtml(t("cloud-ai-key-label", "Who pays for inference")) + ':</strong> ' + escapeHtml(ownership) + '</p>' +
      '<p><strong>' + escapeHtml(t("cloud-ai-charge-label", "Charge status")) + ':</strong> ' + escapeHtml(charges[charge] || t("cloud-ai-charge-unknown", "Next use charge unavailable")) + '</p>' +
      '<p><strong>' + escapeHtml(t("cloud-ai-reset-label", "Reset")) + ':</strong> ' + safe(summary.period_end, t("cloud-ai-reset-unknown", "Unavailable")) + '</p>' +
      '<p><strong>' + escapeHtml(t("cloud-ai-as-of-label", "As of")) + ':</strong> ' + safe(summary.as_of, t("cloud-ai-as-of-unknown", "Unavailable")) + '</p>' +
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

  return {
    load: load,
    validUsage: validUsage,
    render: render,
    renderSubscriptions: renderSubscriptions
  };
});
