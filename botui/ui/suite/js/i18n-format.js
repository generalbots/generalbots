(function () {
  "use strict";

  function activeLocale() {
    try {
      return (window.i18n && window.i18n.getLocale()) || "en";
    } catch (e) {
      return "en";
    }
  }

  function formatDate(value, options) {
    try {
      return new Intl.DateTimeFormat(activeLocale(), options).format(new Date(value));
    } catch (e) {
      return String(value);
    }
  }

  function formatNumber(value, options) {
    try {
      return new Intl.NumberFormat(activeLocale(), options).format(value);
    } catch (e) {
      return String(value);
    }
  }

  function formatCurrency(value, currency) {
    try {
      return new Intl.NumberFormat(activeLocale(), {
        style: "currency",
        currency: currency || "USD",
      }).format(value);
    } catch (e) {
      return String(value);
    }
  }

  function formatRelativeTime(value, unit) {
    try {
      return new Intl.RelativeTimeFormat(activeLocale(), { numeric: "auto" }).format(value, unit);
    } catch (e) {
      return String(value);
    }
  }

  if (window.i18n) {
    window.i18n.formatDate = formatDate;
    window.i18n.formatNumber = formatNumber;
    window.i18n.formatCurrency = formatCurrency;
    window.i18n.formatRelativeTime = formatRelativeTime;
  }

  if (!window.gbFormatNumber) {
    window.gbFormatNumber = function (value, options, locale) {
      var loc = locale || (options && options.locale) || activeLocale();
      var opts = options ? Object.assign({}, options) : undefined;
      if (opts) delete opts.locale;
      return formatNumber(value, opts);
    };
  }
  if (!window.gbFormatCurrency) {
    window.gbFormatCurrency = function (value, currency, locale) {
      try {
        return new Intl.NumberFormat(locale || activeLocale(), {
          style: "currency",
          currency: currency || "USD",
        }).format(typeof value === "number" ? value : Number(value));
      } catch (e) {
        return String(value);
      }
    };
  }
})();
