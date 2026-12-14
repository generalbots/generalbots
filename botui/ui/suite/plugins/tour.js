(function (window) {
  "use strict";
  if (!window.GBTour) return;

  /*
   * Plugins walkthrough (#3606). The last stop is administrator-only: a
   * non-admin account never sees it in the suggestion or the step sequence.
   * The tour reads the list and the status line; it never uploads, installs
   * or enables a plugin.
   */
  window.GBTour.define("plugins", {
    version: 1,
    safety: "read-only",
    root: "[data-gb-app='plugins']",
    steps: [
      {
        target: '[data-tour="plugins.list"]',
        titleKey: "tour-plugins-list-title",
        title: "Review before you enable",
        bodyKey: "tour-plugins-list-body",
        body: "Each row shows a plugin, its state and what it can do for your workspace. Opening a detail card is a read-only step.",
        placement: "below",
      },
      {
        target: '[data-tour="plugins.status"]',
        titleKey: "tour-plugins-status-title",
        title: "Read the result",
        bodyKey: "tour-plugins-status-body",
        body: "Install, enable and update results appear here. Nothing changes until you choose an action.",
        placement: "below",
      },
      {
        target: '[data-tour="plugins.upload"]',
        admin: true,
        safety: "preview",
        titleKey: "tour-plugins-upload-title",
        title: "Administrators: load a manifest",
        bodyKey: "tour-plugins-upload-body",
        body: "An administrator can add a manifest here. This tour never uploads or installs a file.",
        placement: "below",
      },
    ],
  });

  window.GBTour.autoStartIfOpen("plugins");
})(window);
