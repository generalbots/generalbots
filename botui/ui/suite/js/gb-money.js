/*
 * One money contract for every commerce surface (#3598).
 *
 * A money value is an exact amount plus an explicit ISO 4217 currency. The
 * locale only decides presentation; it never converts the amount or changes
 * arithmetic. Callers may pass:
 *
 *   GBMoney.format({ amount: "12.30", currency: "BRL" }, { locale: "pt-BR" })
 *   GBMoney.format("12.30", { currency: "USD" })
 *   GBMoney.formatMinor(1230, "USD")
 *
 * A missing amount or a missing currency is rendered as unavailable ("—"),
 * never as zero. When two currencies meet, `sum` returns the groups instead of
 * adding them together; no exchange rate is invented.
 */
(function (global) {
  "use strict";

  var UNAVAILABLE = "\u2014";

  // Currencies whose symbol alone is ambiguous ($, kr, ...). The code is shown
  // so one amount can be followed from the price list to the receipt.
  var AMBIGUOUS = {
    USD: true, CAD: true, AUD: true, NZD: true, SGD: true, HKD: true,
    MXN: true, ARS: true, CLP: true, COP: true, UYU: true,
    SEK: true, NOK: true, DKK: true, ISK: true,
    CNY: true, JPY: true, KRW: true
  };

  function activeLocale(options) {
    if (options && options.locale) return options.locale;
    try {
      if (global.i18n && typeof global.i18n.getLocale === "function") {
        var locale = global.i18n.getLocale();
        if (locale) return locale;
      }
    } catch (e) { /* i18n unavailable */ }
    var doc = global.document && global.document.documentElement;
    return (doc && doc.lang) || "en";
  }

  function normalizeCurrency(currency) {
    if (typeof currency !== "string") return null;
    var code = currency.trim().toUpperCase();
    return /^[A-Z]{3}$/.test(code) ? code : null;
  }

  function decimalString(amount) {
    if (typeof amount === "string") {
      var text = amount.trim();
      return /^[+-]?\d+(\.\d+)?$/.test(text) ? text : null;
    }
    if (typeof amount === "number" && isFinite(amount)) return String(amount);
    return null;
  }

  function fractionDigits(amount) {
    var dot = amount.indexOf(".");
    return dot < 0 ? 0 : Math.min(20, amount.length - dot - 1);
  }

  function currencyDisplay(currency, options) {
    if (options && options.currencyDisplay) return options.currencyDisplay;
    return AMBIGUOUS[currency] ? "code" : "symbol";
  }

  function unavailable(options) {
    return (options && options.unavailable) || UNAVAILABLE;
  }

  /**
   * Split a decimal string into a sign, an integer part and a fraction part
   * without going through a binary float.
   */
  function parts(amount) {
    var text = decimalString(amount);
    if (text == null) return null;
    var negative = text.charAt(0) === "-";
    if (negative || text.charAt(0) === "+") text = text.slice(1);
    var dot = text.indexOf(".");
    var whole = dot < 0 ? text : text.slice(0, dot);
    var fraction = dot < 0 ? "" : text.slice(dot + 1);
    return { negative: negative, whole: whole, fraction: fraction };
  }

  function scaled(value, digits) {
    var text = value.fraction;
    while (text.length < digits) text += "0";
    return BigInt(value.whole + text.slice(0, digits));
  }

  function addDecimals(amounts) {
    var parsed = [];
    var maxDigits = 0;
    amounts.forEach(function (amount) {
      var value = parts(amount);
      if (!value) return;
      parsed.push(value);
      maxDigits = Math.max(maxDigits, value.fraction.length);
    });
    if (!parsed.length) return null;
    var total = BigInt(0);
    parsed.forEach(function (value) {
      var scaledValue = scaled(value, maxDigits);
      total += value.negative ? -scaledValue : scaledValue;
    });
    var negative = total < BigInt(0);
    var digits = (negative ? -total : total).toString();
    while (digits.length <= maxDigits) digits = "0" + digits;
    var whole = maxDigits > 0 ? digits.slice(0, -maxDigits) : digits;
    var fraction = maxDigits > 0 ? digits.slice(-maxDigits) : "";
    return (negative ? "-" : "") + whole + (fraction ? "." + fraction : "");
  }

  /**
   * Multiply an exact decimal amount by a positive integer quantity without
   * converting the amount to a binary float first.
   */
  function multiply(amount, quantity) {
    var value = parts(amount);
    var count = Number(quantity);
    if (!value || !isFinite(count)) return null;
    var times = Math.round(Math.abs(count));
    var total = scaled(value, value.fraction.length) * BigInt(times);
    var negative = value.negative && times !== 0;
    var digits = total.toString();
    var places = value.fraction.length;
    while (digits.length <= places) digits = "0" + digits;
    var whole = places > 0 ? digits.slice(0, -places) : digits;
    var fraction = places > 0 ? digits.slice(-places) : "";
    return (negative ? "-" : "") + whole + (fraction ? "." + fraction : "");
  }

  /** Round an exact decimal amount half away from zero. */
  function round(amount, places) {
    var value = parts(amount);
    if (!value) return null;
    var digits = Math.max(0, Math.min(20, Number(places) || 0));
    var unsigned = scaled(value, value.fraction.length);
    var scaledValue = value.negative ? -unsigned : unsigned;
    var divisor = BigInt(10) ** BigInt(value.fraction.length - digits > 0 ? value.fraction.length - digits : 0);
    var rounded = (scaledValue + (scaledValue >= BigInt(0) ? divisor / BigInt(2) : -(divisor / BigInt(2)))) / divisor;
    var negative = rounded < BigInt(0);
    var text = (negative ? -rounded : rounded).toString();
    while (text.length <= digits) text = "0" + text;
    var whole = digits > 0 ? text.slice(0, -digits) : text;
    var fraction = digits > 0 ? text.slice(-digits) : "";
    return (negative ? "-" : "") + whole + (fraction ? "." + fraction : "");
  }

  /** Read the canonical value out of a number, string or contract object. */
  function normalize(value, options) {
    options = options || {};
    if (value === null || value === undefined) return null;
    if (typeof value === "object") {
      var amount = value.amount;
      if (amount == null) amount = value.value;
      if (amount == null) amount = value.price;
      var cents = value.amount_cents;
      if (cents == null) cents = value.amountCents;
      return {
        amount: amount != null ? decimalString(amount) : null,
        amount_cents: cents == null ? null : String(cents),
        currency: normalizeCurrency(value.currency || options.currency),
        locale: value.locale || options.locale
      };
    }
    return {
      amount: decimalString(value),
      amount_cents: null,
      currency: normalizeCurrency(options.currency),
      locale: options.locale
    };
  }

  function formatMinor(cents, currency, options) {
    var value = Number(cents);
    if (!isFinite(value)) return unavailable(options);
    return format({ amount: (value / 100).toFixed(2), currency: currency }, options);
  }

  function format(value, options) {
    options = options || {};
    var contract = normalize(value, options);
    if (!contract) return unavailable(options);
    if (!contract.currency) return unavailable(options);
    var amount = contract.amount;
    if (amount == null && contract.amount_cents != null) {
      var centsNumber = Number(contract.amount_cents);
      if (!isFinite(centsNumber)) return unavailable(options);
      amount = (centsNumber / 100).toFixed(2);
    }
    if (amount == null) return unavailable(options);
    var digits = fractionDigits(amount);
    var locale = contract.locale || activeLocale(options);
    var formatOptions = {
      style: "currency",
      currency: contract.currency,
      currencyDisplay: currencyDisplay(contract.currency, options)
    };
    // Keep the currency's standard precision (2 for USD/BRL, 0 for JPY) and
    // only widen it when the input itself carries more fractional digits.
    if (digits > 2) {
      formatOptions.minimumFractionDigits = Math.min(digits, 20);
      formatOptions.maximumFractionDigits = Math.min(digits, 20);
    }
    try {
      return new Intl.NumberFormat(locale, formatOptions).format(Number(amount));
    } catch (e) {
      return amount + " " + contract.currency;
    }
  }

  /**
   * Group amounts by currency. Returns `{ currency, amount }` when every item
   * shares one currency, otherwise `{ mixed: true, groups: [...] }`. Items
   * without a currency are reported in `unavailable` and are never counted as
   * zero.
   */
  function sum(values, options) {
    options = options || {};
    var grouped = {};
    var order = [];
    var missing = 0;
    (values || []).forEach(function (value) {
      var contract = normalize(value, options);
      if (!contract || contract.amount == null || !contract.currency) {
        missing += 1;
        return;
      }
      var currency = contract.currency;
      if (!grouped[currency]) {
        grouped[currency] = { currency: currency, amounts: [] };
        order.push(currency);
      }
      grouped[currency].amounts.push(contract.amount);
    });
    var groups = order.map(function (currency) {
      return {
        currency: currency,
        amount: addDecimals(grouped[currency].amounts),
        locale: options.locale
      };
    });
    if (groups.length === 1 && !missing) {
      return { mixed: false, currency: groups[0].currency, amount: groups[0].amount, locale: options.locale };
    }
    return { mixed: true, groups: groups, unavailable: missing };
  }

  function formatTotal(values, options) {
    var total = sum(values, options);
    if (total.mixed) {
      if (!total.groups.length) return unavailable(options);
      return total.groups.map(function (group) { return format(group, options); }).join(" \u00b7 ");
    }
    return format(total, options);
  }

  /**
   * Upgrade server-rendered values in place. Elements opt in with
   * `data-money` and expose the exact amount in `data-money-amount` (or
   * `data-price`) and the ISO code in `data-money-currency` / `data-currency`.
   */
  function apply(root) {
    var scope = root || (global.document || null);
    if (!scope || typeof scope.querySelectorAll !== "function") return;
    scope.querySelectorAll("[data-money], [data-money-amount]").forEach(function (el) {
      var amount = el.getAttribute("data-money-amount");
      if (amount == null) amount = el.getAttribute("data-price");
      if (amount == null) amount = el.getAttribute("data-amount");
      var currency = el.getAttribute("data-money-currency") || el.getAttribute("data-currency");
      var options = {
        locale: el.getAttribute("data-money-locale") || undefined,
        unavailable: el.getAttribute("data-money-unavailable") || undefined
      };
      var contract = normalize(amount, { currency: currency, locale: options.locale });
      if (!contract || contract.amount == null || !contract.currency) {
        el.textContent = unavailable(options);
        el.removeAttribute("data-currency");
        el.setAttribute("data-money-unavailable", "true");
        return;
      }
      el.textContent = format(contract, options);
      el.setAttribute("data-currency", contract.currency);
      el.setAttribute("data-money-amount", contract.amount);
      el.removeAttribute("data-money-unavailable");
    });
  }

  var api = {
    locale: activeLocale,
    normalizeCurrency: normalizeCurrency,
    normalize: normalize,
    format: format,
    formatMinor: formatMinor,
    multiply: multiply,
    round: round,
    sum: sum,
    formatTotal: formatTotal,
    apply: apply,
    unavailable: UNAVAILABLE
  };

  global.GBMoney = api;
  if (global.GBAppKit) global.GBAppKit.money = api;
})(window);
