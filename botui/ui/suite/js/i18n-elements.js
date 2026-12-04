(function () {
  "use strict";
  var shared = window.__gbI18nShared || {};
  var t = shared.t;

  function elementParams(element) {
    const paramsAttr = element.getAttribute("data-i18n-params");
    if (!paramsAttr) return null;
    try {
      return JSON.parse(paramsAttr);
    } catch (e) {
      console.warn("i18n: Invalid params JSON", paramsAttr);
      return null;
    }
  }

  function translateElement(element) {
    const key = element.getAttribute("data-i18n");
    if (key) {
      const params = elementParams(element);
      const value = t(key, params);
      if (value !== key) element.textContent = value;
    }

    const htmlKey = element.getAttribute("data-i18n-html");
    if (htmlKey) {
      const value = t(htmlKey, elementParams(element));
      if (value !== htmlKey) element.innerHTML = value;
    }

    const placeholderKey = element.getAttribute("data-i18n-placeholder");
    if (placeholderKey) {
      const value = t(placeholderKey);
      if (value !== placeholderKey) element.setAttribute("placeholder", value);
    }

    const titleKey = element.getAttribute("data-i18n-title");
    if (titleKey) {
      const value = t(titleKey);
      if (value !== titleKey) element.setAttribute("title", value);
    }

    const ariaLabelKey = element.getAttribute("data-i18n-aria-label");
    if (ariaLabelKey) {
      const value = t(ariaLabelKey);
      if (value !== ariaLabelKey) element.setAttribute("aria-label", value);
    }

    const labelKey = element.getAttribute("data-i18n-label");
    if (labelKey) {
      const value = t(labelKey);
      if (value !== labelKey) element.setAttribute("label", value);
    }

    const valueKey = element.getAttribute("data-i18n-value");
    if (valueKey) {
      const value = t(valueKey);
      if (value !== valueKey) element.setAttribute("value", value);
    }
  }

  function translatePage(root) {
    const container = root || document;

    const elements = container.querySelectorAll(
      "[data-i18n], [data-i18n-html], [data-i18n-placeholder], [data-i18n-title], [data-i18n-aria-label], [data-i18n-label], [data-i18n-value]",
    );

    elements.forEach(translateElement);

    const titleKey = document.documentElement.getAttribute("data-i18n-document-title");
    if (titleKey) {
      const value = t(titleKey);
      if (value !== titleKey) document.title = value;
    }
  }

  shared.translatePage = translatePage;
  shared.translateElement = translateElement;
  if (window.i18n) {
    window.i18n.translatePage = translatePage;
    window.i18n.translateElement = translateElement;
  }
})();
