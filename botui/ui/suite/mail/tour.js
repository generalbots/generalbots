(function (window) {
  "use strict";
  if (!window.GBTour) return;

  /*
   * Mail walkthrough (#3606). A mailbox is a prerequisite: when the account
   * has none, Help explains it instead of starting a tour against an empty
   * rail. The tour points at a draft composer but never sends anything.
   */
  window.GBTour.define("mail", {
    version: 1,
    safety: "read-only",
    root: ".mail-layout",
    setup: function (root) {
      if (!root) return true;
      var select = root.querySelector("#mail-account-select");
      if (!select || typeof select.querySelectorAll !== "function") return true;
      return select.querySelectorAll("option").length > 0;
    },
    setupReasonKey: "tour-mail-setup",
    setupReason: "Add a mailbox in Mail to start its tour.",
    steps: [
      {
        target: '[data-tour="mail.mailbox"]',
        titleKey: "tour-mail-mailbox-title",
        title: "Your mailbox",
        bodyKey: "tour-mail-mailbox-body",
        body: "Switch mailboxes here, or add one on your first visit. No message is sent from this tour.",
        placement: "right",
      },
      {
        target: '[data-tour="mail.list"]',
        titleKey: "tour-mail-list-title",
        title: "The conversation list",
        bodyKey: "tour-mail-list-body",
        body: "The list follows the folder you choose. This stop only points at it; nothing is opened or marked read.",
        placement: "right",
      },
      {
        target: '[data-tour="mail.compose"]',
        safety: "preview",
        titleKey: "tour-mail-compose-title",
        title: "Drafts stay local",
        bodyKey: "tour-mail-compose-body",
        body: "New message opens a local draft. It leaves your machine only when you press Send.",
        placement: "right",
      },
    ],
  });

  window.GBTour.autoStartIfOpen("mail");
})(window);
