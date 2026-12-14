(function (window) {
  "use strict";
  if (!window.GBTour) return;

  /*
   * About walkthrough (#3606). Every stop only reads the page: checking for
   * updates asks the server, copying diagnostics writes to the clipboard, and
   * nothing installs or changes the build from here.
   */
  window.GBTour.define("about", {
    version: 1,
    safety: "read-only",
    root: ".about-container",
    steps: [
      {
        target: "#about-check-update",
        titleKey: "tour-about-update-title",
        title: "Check for updates",
        bodyKey: "tour-about-update-body",
        body: "Check update asks the server for a newer build. Nothing installs until you review and confirm.",
        placement: "below",
      },
      {
        target: '[data-tour="about.features"]',
        titleKey: "tour-about-features-title",
        title: "What is enabled",
        bodyKey: "tour-about-features-body",
        body: "These badges list the capabilities in this build and the apps that are turned on for your account.",
        placement: "above",
      },
      {
        target: "#about-copy-diagnostics",
        safety: "preview",
        titleKey: "tour-about-diagnostics-title",
        title: "Share diagnostics",
        bodyKey: "tour-about-diagnostics-body",
        body: "Copy diagnostics puts the version and build details on your clipboard. Review them before you paste anywhere.",
        placement: "below",
      },
    ],
  });

  window.GBTour.autoStartIfOpen("about");
})(window);
