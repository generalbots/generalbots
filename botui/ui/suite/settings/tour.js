(function (window) {
  "use strict";
  if (!window.GBTour) return;

  /*
   * Settings walkthrough (#3606). Read-only: it points at Find, the workspace
   * card and the pending-preview footer without applying, reverting or saving
   * anything the account already had open.
   */
  window.GBTour.define("settings", {
    version: 1,
    safety: "read-only",
    root: "[data-gb-app='settings']",
    steps: [
      {
        target: '[data-tour="settings.find"]',
        titleKey: "tour-settings-find-title",
        title: "Find any setting",
        bodyKey: "tour-settings-find-body",
        body: "Type in Find a setting to jump to a section. Your current edits stay in place while you look around.",
        placement: "right",
      },
      {
        target: '[data-tour="settings.workspace"]',
        titleKey: "tour-settings-workspace-title",
        title: "This workspace",
        bodyKey: "tour-settings-workspace-body",
        body: "Your identity, plan and edition live here. This card is read-only, so nothing changes while the tour is open.",
        placement: "below",
      },
      {
        target: '[data-tour="settings.preview"]',
        safety: "preview",
        titleKey: "tour-settings-preview-title",
        title: "Preview before you apply",
        bodyKey: "tour-settings-preview-body",
        body: "Appearance changes stay pending here until you choose Apply. A draft you had before the tour is never discarded.",
        placement: "above",
      },
    ],
  });

  window.GBTour.autoStartIfOpen("settings");
})(window);
