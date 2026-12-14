(function (window) {
  "use strict";
  if (!window.GBTour) return;

  /*
   * Learn walkthrough (#3606). Previewing a course opens the outline modal;
   * enrolling is a separate choice and nothing is published by the tour.
   */
  window.GBTour.define("learn", {
    version: 1,
    safety: "read-only",
    root: "[data-gb-app='learn']",
    steps: [
      {
        target: '[data-tour="learn.preview"]',
        safety: "preview",
        titleKey: "tour-learn-preview-title",
        title: "Preview a course",
        bodyKey: "tour-learn-preview-body",
        body: "Preview shows the course outline. Enrolling is a separate choice; nothing is published by this tour.",
        placement: "below",
      },
      {
        target: '[data-tour="learn.tabs"]',
        titleKey: "tour-learn-tabs-title",
        title: "Courses and more",
        bodyKey: "tour-learn-tabs-body",
        body: "Switch between courses, certifications, creator tools and progress without losing your place.",
        placement: "below",
      },
      {
        target: '[data-tour="learn.stats"]',
        titleKey: "tour-learn-stats-title",
        title: "Your progress",
        bodyKey: "tour-learn-stats-body",
        body: "Hours, completed courses and badges reflect your account. This tour never changes them.",
        placement: "below",
      },
    ],
  });

  window.GBTour.autoStartIfOpen("learn");
})(window);
