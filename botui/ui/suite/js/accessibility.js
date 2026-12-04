"use strict";

(function () {
  function t(key, fallback) {
    return window.gbT ? window.gbT(key, fallback) : fallback;
  }

  function addSkipNav() {
    if (document.getElementById("gb-skip-nav")) return;
    var target = document.getElementById("desktop-content");
    if (target) target.setAttribute("tabindex", "-1");
    var skip = document.createElement("a");
    skip.id = "gb-skip-nav";
    skip.className = "gb-skip-nav";
    skip.href = target ? "#desktop-content" : "#messages";
    skip.tabIndex = 0;
    skip.textContent = t("a11y-skip-to-content", "Skip to main content");
    skip.style.cssText = "position:fixed;top:-100px;left:50%;transform:translateX(-50%);background:var(--id-accent);color:var(--id-on-accent);padding:var(--id-space-2) var(--id-space-5);border-radius:0 0 var(--id-radius-sm) var(--id-radius-sm);z-index:var(--z-blocker);font-family:var(--id-font-sans);font-size:var(--id-text-sm);font-weight:600;text-decoration:none;transition:top var(--id-dur-fast) var(--id-ease);";
    skip.addEventListener("focus", function () { skip.style.top = "0"; });
    skip.addEventListener("blur", function () { skip.style.top = "-100px"; });
    document.body.insertBefore(skip, document.body.firstChild);
  }

  function addAriaLandmarks() {
    var chat = document.getElementById("chat-app");
    if (chat && !chat.getAttribute("role")) {
      chat.setAttribute("role", "region");
      chat.setAttribute("aria-label", t("a11y-chat-conversation", "Chat conversation"));
    }
    var messages = document.getElementById("messages");
    if (messages) {
      messages.setAttribute("role", "log");
      messages.setAttribute("aria-live", "polite");
      messages.setAttribute("aria-label", t("a11y-chat-messages", "Chat messages"));
    }
    var chatForm = document.getElementById("chatForm");
    if (chatForm) {
      chatForm.setAttribute("role", "form");
      chatForm.setAttribute("aria-label", t("a11y-send-message", "Send message"));
    }
    var input = document.getElementById("messageInput");
    if (input) {
      input.setAttribute("aria-label", t("a11y-type-message", "Type your message"));
    }
    var sendBtn = document.getElementById("sendBtn");
    if (sendBtn) {
      sendBtn.setAttribute("aria-label", t("a11y-send-message", "Send message"));
    }
  }

  function activateRoleButtonsWithKeyboard(e) {
    if (e.defaultPrevented) return;
    if (e.key !== "Enter" && e.key !== " " && e.key !== "Spacebar") return;
    if (e.altKey || e.ctrlKey || e.metaKey) return;
    var el = e.target;
    if (!el || !el.getAttribute || el.getAttribute("role") !== "button") return;
    var tag = el.tagName;
    if (tag === "BUTTON" || tag === "A" || tag === "INPUT" || tag === "SUMMARY") return;
    if (el.getAttribute("aria-disabled") === "true" || el.disabled) return;
    e.preventDefault();
    el.click();
  }

  function setupGlobalShortcuts() {
    document.addEventListener("keydown", activateRoleButtonsWithKeyboard);
    document.addEventListener("keydown", function (e) {
      if (e.target.tagName === "INPUT" || e.target.tagName === "TEXTAREA" || e.target.isContentEditable) return;

      if (e.key === "/" && !e.ctrlKey && !e.metaKey) {
        e.preventDefault();
        var input = document.getElementById("messageInput");
        if (input) input.focus();
      }

      if (e.key === "?" && e.shiftKey) {
        if (window.GBWindowKeyboardShortcuts && typeof window.GBWindowKeyboardShortcuts.help === "function") return;
        e.preventDefault();
        showKeyboardHelp();
      }

      if (e.key === "Escape") {
        if (document.getElementById("keyboard-help-modal")) {
          e.preventDefault();
          closeKeyboardHelp();
          return;
        }
        var modals = document.querySelectorAll('[id$="-modal"], .gb-artifact-panel, #gb-sandbox-panel');
        if (modals.length > 0) {
          var last = modals[modals.length - 1];
          if (last.remove) last.remove();
        }
      }

      if ((e.ctrlKey || e.metaKey) && !e.shiftKey && e.key === "k") {
        e.preventDefault();
        if (window.CommandPalette && typeof CommandPalette.toggle === "function") {
          CommandPalette.toggle();
        }
      }

      if ((e.ctrlKey || e.metaKey) && e.key === ",") {
        e.preventDefault();
        if (window.GBPrivacy) GBPrivacy.showPanel();
      }
    });
  }

  function showKeyboardHelp() {
    var modal = document.getElementById("keyboard-help-modal");
    if (modal) { closeKeyboardHelp(); return; }
    var returnFocus = document.activeElement;
    modal = document.createElement("div");
    modal.id = "keyboard-help-modal";
    modal.setAttribute("role", "dialog");
    modal.setAttribute("aria-modal", "true");
    modal.setAttribute("aria-labelledby", "keyboard-help-title");
    modal.style.cssText = "position:fixed;top:0;left:0;width:100%;height:100%;background:var(--id-overlay-heavy);display:flex;align-items:center;justify-content:center;z-index:var(--z-blocker);";

    var shortcuts = [
      ["/", t("a11y-shortcut-focus-chat", "Focus chat input")],
      ["Shift + ?", t("a11y-shortcut-show-help", "Show this help")],
      ["Escape", t("a11y-shortcut-escape", "Close modal / clear selection")],
      ["Ctrl + K", t("a11y-shortcut-command-palette", "Command palette")],
      ["Ctrl + ,", t("a11y-shortcut-privacy", "Privacy settings")],
      ["PageUp / PageDown", t("a11y-shortcut-scroll-history", "Scroll chat history")],
      ["Tab", t("a11y-shortcut-navigate", "Navigate between elements")],
      ["Enter", t("a11y-shortcut-activate", "Activate focused element")],
      ["Delete", t("a11y-shortcut-delete-files", "Delete selected files (Drive)")],
      ["Ctrl + A", t("a11y-shortcut-select-all", "Select all files (Drive)")],
      ["Ctrl + C / X / V", t("a11y-shortcut-clipboard", "Copy / Cut / Paste files")],
      ["Backspace", t("a11y-shortcut-navigate-up", "Navigate up in Drive")],
      ["F2", t("a11y-shortcut-rename", "Rename selected file")],
    ];

    var rows = shortcuts.map(function (s) {
      return '<tr><td style="padding:var(--id-space-1) var(--id-space-3);"><kbd style="background:var(--id-fill);border:1px solid var(--id-line);border-radius:var(--id-radius-sm);padding:2px var(--id-space-2);font-family:var(--id-font-mono);font-size:var(--id-text-xs);color:var(--id-ink);">' + s[0] + '</kbd></td><td style="padding:var(--id-space-1) var(--id-space-3);color:var(--id-muted);font-size:var(--id-text-xs);">' + s[1] + '</td></tr>';
    }).join("");

    modal.innerHTML = '<div style="background:var(--id-surface-solid);border:1px solid var(--id-line);border-radius:var(--id-radius-card);box-shadow:var(--id-shadow-float);width:90%;max-width:480px;max-height:80vh;overflow-y:auto;padding:var(--id-space-6);">'
      + '<div style="display:flex;justify-content:space-between;align-items:center;margin-bottom:var(--id-space-4);"><h3 id="keyboard-help-title" style="margin:0;color:var(--id-ink);font-family:var(--id-font-heading);font-size:var(--id-text-lg);">' + t("a11y-keyboard-shortcuts", "Keyboard Shortcuts") + '</h3><button type="button" id="keyboard-help-close" aria-label="' + t("action-close", "Close") + '" style="background:none;border:none;color:var(--id-muted);font-size:var(--id-text-xl);line-height:1;cursor:pointer;padding:var(--id-space-1);">×</button></div>'
      + '<table style="width:100%;border-collapse:collapse;">' + rows + '</table>'
      + '</div>';
    document.body.appendChild(modal);
    modal.addEventListener("click", function (e) {
      if (e.target === modal) closeKeyboardHelp();
      else if (e.target && e.target.id === "keyboard-help-close") closeKeyboardHelp();
    });
    modal.__gbReturnFocus = returnFocus;
    trapFocusInModal(modal);
  }

  function closeKeyboardHelp() {
    var modal = document.getElementById("keyboard-help-modal");
    if (!modal) return;
    var back = modal.__gbReturnFocus;
    modal.remove();
    if (back && typeof back.focus === "function" && document.contains(back)) back.focus();
  }

  function focusableIn(modal) {
    var selector = 'button:not([disabled]), [href], input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])';
    return Array.prototype.filter.call(modal.querySelectorAll(selector), function (el) {
      return el.getClientRects().length > 0;
    });
  }

  function trapFocusInModal(modal) {
    if (!modal || modal.__gbFocusTrap) return;
    modal.__gbFocusTrap = true;
    modal.addEventListener("keydown", function (e) {
      if (e.key !== "Tab") return;
      var list = focusableIn(modal);
      if (list.length === 0) return;
      var first = list[0];
      var last = list[list.length - 1];
      if (e.shiftKey) {
        if (document.activeElement === first) { e.preventDefault(); last.focus(); }
      } else if (document.activeElement === last) {
        e.preventDefault(); first.focus();
      }
    });
    var initial = focusableIn(modal)[0];
    if (initial) initial.focus();
  }

  function applyReducedMotion() {
    if (window.matchMedia && window.matchMedia("(prefers-reduced-motion: reduce)").matches) {
      var style = document.createElement("style");
      style.id = "gb-reduced-motion";
      style.textContent = "*, *::before, *::after { animation-duration: 0.01ms !important; animation-iteration-count: 1 !important; transition-duration: 0.01ms !important; }";
      document.head.appendChild(style);
    }
  }

  function applyHighContrast() {
    if (window.matchMedia && window.matchMedia("(prefers-contrast: more)").matches) {
      var style = document.createElement("style");
      style.id = "gb-high-contrast";
      style.textContent = ":root { --border: #888 !important; --text: #fff !important; --text-secondary: #ccc !important; } .message-content { border: 1px solid #555; }";
      document.head.appendChild(style);
    }
  }

  function observeNewModals() {
    var observer = new MutationObserver(function (mutations) {
      mutations.forEach(function (m) {
        m.addedNodes.forEach(function (node) {
          if (node.nodeType === 1 && node.id && node.id.indexOf("-modal") !== -1) {
            trapFocusInModal(node);
          }
        });
      });
    });
    observer.observe(document.body, { childList: true });
  }

  function init() {
    addSkipNav();
    addAriaLandmarks();
    setupGlobalShortcuts();
    applyReducedMotion();
    applyHighContrast();
    observeNewModals();
    document.body.addEventListener("htmx:afterSwap", addAriaLandmarks);
    var chatObserver = new MutationObserver(function () {
      if (document.getElementById("messages")) addAriaLandmarks();
    });
    chatObserver.observe(document.body, { childList: true, subtree: true });
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", init);
  } else {
    init();
  }

  window.GBAccessibility = {
    showKeyboardHelp: showKeyboardHelp,
    closeKeyboardHelp: closeKeyboardHelp,
    trapFocus: trapFocusInModal,
  };
})();
