(function (window) {
  "use strict";
  if (!window.GBTour) return;

  /*
   * Store walkthrough (#3606). Search, categories and a card only reveal what
   * an app adds. No install, upgrade or purchase is started by the tour.
   */
  window.GBTour.define("store", {
    version: 1,
    safety: "read-only",
    root: "#gb-store",
    steps: [
      {
        target: '[data-tour="store.search"]',
        titleKey: "tour-store-search-title",
        title: "Search the catalog",
        bodyKey: "tour-store-search-body",
        body: "Search by app, provider or capability before you open anything.",
        placement: "below",
      },
      {
        target: '[data-tour="store.categories"]',
        titleKey: "tour-store-categories-title",
        title: "Browse by category",
        bodyKey: "tour-store-categories-body",
        body: "Categories narrow the catalog. Selecting one only filters the list.",
        placement: "below",
      },
      {
        target: '[data-tour="store.grid"]',
        safety: "preview",
        titleKey: "tour-store-grid-title",
        title: "Preview before you install",
        bodyKey: "tour-store-grid-body",
        body: "A card lists what the app adds and what it needs. Nothing is installed or purchased until you confirm.",
        placement: "above",
      },
    ],
  });

  window.GBTour.autoStartIfOpen("store");
})(window);
