/* #4231 — enhance the comparison only when Products identifies one revision. */
(function (root) {
  "use strict";
  function offerForHome(quote, data) {
    var matches = quote.publishedOffers(data).filter(function (offer) {
      return quote.offerMatchesPlan(offer, "shared") && offer.interval === "monthly";
    });
    if (matches.length !== 1) return null;
    var offer = matches[0];
    if (!offer.offer_code || !Number.isSafeInteger(offer.revision) || offer.revision < 1 ||
        !Number.isSafeInteger(offer.unit_amount_minor) || offer.unit_amount_minor < 0 ||
        !/^[A-Za-z]{3}$/.test(offer.currency || "")) return null;
    return offer;
  }

  function dismissalKey(account, organization, offer) {
    if (!account || !organization || !offer) return null;
    return "gb-home-stay:" + JSON.stringify([account, organization, offer.seller_branch_id,
      offer.offer_code, offer.revision]);
  }

  function removeInvitation(node, forceFocus) {
    var active = root.document && root.document.activeElement;
    var restoreFocus = forceFocus || (active && typeof node.contains === "function" && node.contains(active));
    var create = restoreFocus && node.parentNode && node.parentNode.querySelector
      ? node.parentNode.querySelector("[data-chfb-action=new-bot]") : null;
    node.remove();
    if (create && typeof create.focus === "function") create.focus();
  }

  function enhance(node, organization, request) {
    var key = null;
    var dismissed = false;
    function remember() {
      if (key) {
        try { root.localStorage.setItem(key, "1"); } catch (_) { /* in-memory only */ }
      }
    }
    node.querySelector("[data-chfb-stay]").addEventListener("click", function () {
      dismissed = true;
      remember();
      removeInvitation(node, true);
    });
    if (!root.GBCloudQuote) return;
    Promise.all([request("/api/cloud/offers"), request("/api/auth/me").catch(function () { return {}; })])
      .then(function (results) {
        var offer = offerForHome(root.GBCloudQuote, results[0]);
        if (!offer || (!node.isConnected && !dismissed)) return;
        var me = results[1] || {};
        if (me.is_anonymous === false && me.organization_id === organization) {
          key = dismissalKey(me.user_id || me.id, organization, offer);
        }
        if (dismissed) { remember(); return; }
        try {
          if (key && root.localStorage.getItem(key) === "1") { removeInvitation(node); return; }
        } catch (_) { /* storage disabled */ }
        var period = root.gbT ? root.gbT("cloud-period-monthly", "Monthly") : "Monthly";
        node.querySelector(".chfb-standard-title").textContent += " · " + period + " " +
          root.GBCloudQuote.formatMoney(offer.unit_amount_minor, offer.currency);
      }).catch(function () { /* retain the comparison without quoting a price */ });
  }

  var api = { offerForHome: offerForHome, dismissalKey: dismissalKey, enhance: enhance };
  if (typeof module !== "undefined" && module.exports) module.exports = api;
  else root.GBHomeOffer = api;
})(typeof window === "undefined" ? globalThis : window);
