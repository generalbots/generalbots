"use strict";

window.GBArtifactOverlay = window.GBArtifactOverlay || (function () {
  var FOCUSABLE = "a[href], button:not([disabled]), iframe, input:not([disabled])," +
    " select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex='-1'])";
  var state = null;

  function host() {
    return document.getElementById("chat-app") || document.body;
  }

  function focusables(root) {
    var found = root.querySelectorAll(FOCUSABLE);
    var list = [];
    for (var i = 0; i < found.length; i += 1) {
      if (!found[i].hidden && found[i].offsetParent !== null) list.push(found[i]);
    }
    return list;
  }

  function focusEl(el) {
    if (!el || !el.isConnected) return;
    try { el.focus({ preventScroll: true }); } catch (e) { el.focus(); }
  }

  function onKeyDown(event) {
    if (!state) return;
    if (event.key === "Escape" || event.key === "Esc") {
      event.preventDefault();
      event.stopPropagation();
      close();
      return;
    }
    if (event.key !== "Tab") return;
    var items = focusables(state.box);
    if (!items.length) {
      event.preventDefault();
      return;
    }
    var first = items[0];
    var last = items[items.length - 1];
    var active = document.activeElement;
    var inside = state.box.contains(active);
    if (event.shiftKey && (active === first || !inside)) {
      event.preventDefault();
      last.focus();
    } else if (!event.shiftKey && (active === last || !inside)) {
      event.preventDefault();
      first.focus();
    }
  }

  function open(box, options) {
    if (!box) return null;
    options = options || {};
    if (state && state.box === box) return state.overlay;
    if (state) close();

    var placeholder = document.createComment("gb-artifact-anchor");
    if (box.parentNode) box.parentNode.insertBefore(placeholder, box);

    var overlay = document.createElement("div");
    overlay.className = "gb-artifact-overlay";
    overlay.setAttribute("role", "dialog");
    overlay.setAttribute("aria-modal", "true");
    overlay.setAttribute("aria-label", options.label || ((typeof gbT === "function") ? gbT("chat-expanded-preview", "Expanded preview") : "Expanded preview"));
    overlay.tabIndex = -1;
    var frame = document.createElement("div");
    frame.className = "gb-artifact-overlay-frame";
    frame.appendChild(box);
    overlay.appendChild(frame);
    overlay.addEventListener("pointerdown", function (event) {
      if (event.target === overlay) close();
    });

    var messages = document.getElementById("messages");
    state = {
      box: box,
      overlay: overlay,
      placeholder: placeholder,
      scrollTop: messages ? messages.scrollTop : null,
      bodyOverflow: document.body.style.overflow,
      onClose: typeof options.onClose === "function" ? options.onClose : null,
      focusEl: options.focusEl || null,
    };
    document.body.style.overflow = "hidden";
    box.classList.add("gb-artifact-expanded");
    host().appendChild(overlay);
    document.addEventListener("keydown", onKeyDown, true);
    if (state.focusEl && state.focusEl.isConnected) {
      focusEl(state.focusEl);
    } else {
      var items = focusables(box);
      focusEl(items.length ? items[0] : box);
    }
    return overlay;
  }

  function close(box) {
    if (!state) return;
    if (box && state.box !== box) return;
    var done = state;
    state = null;
    document.removeEventListener("keydown", onKeyDown, true);
    document.body.style.overflow = done.bodyOverflow;
    done.box.classList.remove("gb-artifact-expanded");
    if (done.placeholder.parentNode) {
      done.placeholder.parentNode.replaceChild(done.box, done.placeholder);
    } else {
      done.box.remove();
    }
    if (done.overlay.parentNode) done.overlay.remove();
    var messages = document.getElementById("messages");
    if (messages && done.scrollTop !== null) messages.scrollTop = done.scrollTop;
    focusEl(done.focusEl);
    if (done.onClose) done.onClose();
  }

  function isOpen(box) {
    return !!state && (!box || state.box === box);
  }

  function collapse(box, button) {
    if (!box) return;
    close(box);
    box.classList.remove("expanded");
    if (button) {
      button.textContent = (typeof gbT === "function") ? gbT("chat-expand", "Expand") : "Expand";
      button.setAttribute("aria-expanded", "false");
    }
  }

  function toggle(box, button, options) {
    if (!box) return;
    if (box.classList.contains("expanded")) {
      collapse(box, button);
      return;
    }
    options = options || {};
    box.classList.add("expanded");
    if (button) {
      button.textContent = (typeof gbT === "function") ? gbT("chat-collapse", "Collapse") : "Collapse";
      button.setAttribute("aria-expanded", "true");
    }
    open(box, {
      label: options.label,
      focusEl: button || null,
      onClose: function () {
        box.classList.remove("expanded");
        if (button) {
          button.textContent = (typeof gbT === "function") ? gbT("chat-expand", "Expand") : "Expand";
          button.setAttribute("aria-expanded", "false");
        }
      },
    });
  }

  return { open: open, close: close, toggle: toggle, isOpen: isOpen };
})();
