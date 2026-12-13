(function (window, document) {
  "use strict";
  var N = document.__gb_mod_htmx_app;
  if (!N) return;
  var initHTMX = N.initHTMX;
  var showNotification = N.showNotification;
  var appendMessage = N.appendMessage;
  var updateConnectionStatus = N.updateConnectionStatus;
  var config = N.config;
  function initNavigation() {
    document.addEventListener("htmx:pushedIntoHistory", (event) => {
      const path = event.detail.path;
      updateActiveNav(path);
    });

    document.addEventListener("htmx:afterSwap", (event) => {
      setTimeout(() => {
        const path = window.location.hash || window.location.pathname;
        updateActiveNav(path);
      }, 10);
    });

    window.addEventListener("hashchange", (event) => {
      updateActiveNav(window.location.hash);
    });

    window.addEventListener("popstate", (event) => {
      updateActiveNav(window.location.hash || window.location.pathname);
    });

    document.addEventListener("click", (event) => {
      const appTab = event.target.closest(".app-tab");
      const appItem = event.target.closest(".app-item");

      if (appTab || appItem) {
        const element = appTab || appItem;
        const href = element.getAttribute("href");
        if (href) {
          updateActiveNav(href);
        }
      }
    });
  }

  function getCurrentSection() {
    const hash = window.location.hash;
    if (hash && hash.length > 1) {
      return hash.replace(/^#\/?/, "").split("/")[0].split("?")[0];
    }
    return "chat";
  }

  function updateActiveNav(path) {
    let section;
    if (path && path.length > 0) {
      section = path
        .replace(/^[/#]+/, "")
        .split("/")[0]
        .split("?")[0];
    }

    if (!section) {
      section = getCurrentSection();
    }

    if (section) {
      document.body.setAttribute("data-app", section);
    }

    document.querySelectorAll(".app-tab.active").forEach((item) => {
      item.classList.remove("active");
    });
    document.querySelectorAll(".app-item.active").forEach((item) => {
      item.classList.remove("active");
    });

    const appsButton = document.getElementById("appsButton");
    if (appsButton) {
      appsButton.classList.remove("active");
    }

    let foundInHeaderTabs = false;
    document.querySelectorAll(".app-tab").forEach((item) => {
      const dataSection = item.getAttribute("data-section");
      const href = item.getAttribute("href");
      const itemSection = dataSection || (href ? href.replace(/^#/, "") : "");
      if (itemSection === section) {
        item.classList.add("active");
        foundInHeaderTabs = true;
      }
    });

    document.querySelectorAll(".app-item").forEach((item) => {
      const href = item.getAttribute("href");
      const dataSection = item.getAttribute("data-section");
      const itemSection = dataSection || (href ? href.replace(/^#/, "") : "");
      if (itemSection === section) {
        item.classList.add("active");
      }
    });

    if (!foundInHeaderTabs && appsButton) {
      appsButton.classList.add("active");
    }

    const sectionName = section.charAt(0).toUpperCase() + section.slice(1);
    document.title = sectionName + " - General Bots";
  }

  function initKeyboardShortcuts() {
    function allowsCommand(e, options) {
      const kb = window.GBKeyboard;
      if (kb && typeof kb.commandAllowed === "function") {
        return kb.commandAllowed(e, options);
      }
      return true;
    }

    document.addEventListener("keydown", (e) => {
      if (e.key === "Enter" && !e.shiftKey) {
        const input = document.getElementById("messageInput");
        if (input && document.activeElement === input) {
          if (!allowsCommand(e, { editor: true })) return;
          e.preventDefault();
          const form = input.closest("form");
          if (form) {
            htmx.trigger(form, "submit");
          }
        }
      }

      if (e.key === "/" && document.activeElement.tagName !== "INPUT") {
        if (!allowsCommand(e, {})) return;
        e.preventDefault();
        const input = document.getElementById("messageInput");
        if (input) input.focus();
      }

      if (e.key === "Escape") {
        const input = document.getElementById("messageInput");
        if (input && document.activeElement === input) {
          if (!allowsCommand(e, { editor: true })) return;
          input.blur();
        }
      }
    });
  }

  function initScrollBehavior() {
    const scrollBtn = document.getElementById("scrollToBottom");
    const messages = document.getElementById("messages");

    if (scrollBtn && messages) {
      messages.addEventListener("scroll", () => {
        const isAtBottom =
          messages.scrollHeight - messages.scrollTop <=
          messages.clientHeight + 100;
        scrollBtn.style.display = isAtBottom ? "none" : "flex";
      });

      scrollBtn.addEventListener("click", () => {
        messages.scrollTo({
          top: messages.scrollHeight,
          behavior: "smooth",
        });
      });
    }
  }

  function initTheme() {
    if (window.ThemeManager) {
      ThemeManager.init();
    }
  }

  function init() {
    gbLog.debug("Initializing HTMX application...");

    initHTMX();

    initNavigation();

    initKeyboardShortcuts();

    initScrollBehavior();

    initTheme();

    updateActiveNav(window.location.hash || "#chat");

    gbLog.debug("HTMX application initialized");
  }

  if (document.readyState === "loading") {
    (function(){ var __cb = init; if (document.readyState === "loading") { document.addEventListener("DOMContentLoaded", __cb); } else { __cb(); } })();
  } else {
    init();
  }

  window.BotServerApp = {
    showNotification,
    appendMessage,
    updateConnectionStatus,
    config,
  };

  N.initNavigation = initNavigation;
  N.getCurrentSection = getCurrentSection;
  N.updateActiveNav = updateActiveNav;
  N.initKeyboardShortcuts = initKeyboardShortcuts;
  N.initScrollBehavior = initScrollBehavior;
  N.initTheme = initTheme;
  N.init = init;
  delete document.__gb_mod_htmx_app;
})(window, document);
