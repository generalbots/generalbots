"use strict";
(function () {
  const cursors = new Map();
  const selections = new Map();
  const typings = new Map();
  let onlineUsers = [];
  let announcedOnce = false;

  function tr(key, fallback, params) {
    var text = fallback;
    if (typeof window.gbT === "function") {
      try { text = window.gbT(key, fallback, params) || fallback; } catch (_) { text = fallback; }
    } else if (window.i18n && typeof window.i18n.t === "function") {
      var value = window.i18n.t(key, params);
      if (value && value !== key) text = value;
    }
    if (params) Object.keys(params).forEach(function (name) {
      text = String(text).replace(new RegExp("\\{\\s*\\$?" + name + "\\s*\\}", "g"), params[name]);
    });
    return text;
  }

  function elById(id) {
    if (!id) return null;
    if (window.SlideCanvas && typeof window.SlideCanvas.elementById === "function") {
      return window.SlideCanvas.elementById(id);
    }
    const escaped = String(id).replace(/\\/g, "\\\\").replace(/"/g, '\\"');
    const inCanvas = document.querySelector('#slide-canvas [data-id="' + escaped + '"]');
    if (inCanvas) return inCanvas;
    return document.querySelector('#slides-content [data-id="' + escaped + '"]');
  }

  function removeOverlay(overlay) {
    if (overlay && overlay.parentNode) overlay.parentNode.removeChild(overlay);
  }

  function removeCursor(userId) {
    const c = cursors.get(userId);
    if (c) removeOverlay(c.overlay);
    cursors.delete(userId);
  }

  function removeSelection(userId) {
    const s = selections.get(userId);
    if (s && s.overlays) s.overlays.forEach(removeOverlay);
    selections.delete(userId);
  }

  function removeUser(userId) {
    removeCursor(userId);
    removeSelection(userId);
  }

  function overlayFor(userId, elementId, name, color, className, showLabel) {
    const el = elById(elementId);
    if (!el) return null;
    const overlay = document.createElement("div");
    overlay.className = className;
    overlay.dataset.userId = userId;
    overlay.setAttribute("aria-hidden", "true");
    overlay.style.cssText =
      "position:absolute;inset:0;border:2px solid " + color + ";border-radius:2px;" +
      "pointer-events:none;z-index:6;box-shadow:0 0 0 1px color-mix(in srgb, var(--id-surface-solid) 20%, transparent);";
    if (showLabel) {
      const tag = document.createElement("div");
      tag.textContent = name;
      tag.setAttribute("aria-hidden", "true");
      tag.style.cssText =
        "position:absolute;top:-18px;left:0;padding:1px 6px;font-size:10px;line-height:14px;" +
        "font-weight:600;color:var(--id-surface-solid);background:" + color + ";border-radius:3px 3px 3px 0;" +
        "white-space:nowrap;pointer-events:none;box-shadow:0 1px 2px color-mix(in srgb, var(--id-ink) 40%, transparent);";
      overlay.appendChild(tag);
    }
    el.appendChild(overlay);
    return overlay;
  }

  function paintCursor(entry) {
    removeOverlay(entry.overlay);
    entry.overlay = overlayFor(
      entry.userId, entry.elementId, entry.name, entry.color,
      "sl-remote-cursor", true
    );
  }

  function paintSelection(entry) {
    if (entry.overlays) entry.overlays.forEach(removeOverlay);
    entry.overlays = [];
    entry.ids.forEach(function (elementId, index) {
      const overlay = overlayFor(
        entry.userId, elementId, entry.name, entry.color,
        "sl-remote-cursor sl-remote-selection", index === 0
      );
      if (overlay) entry.overlays.push(overlay);
    });
  }

  function showCursor(userId, name, color, elementId, slide) {
    removeUser(userId);
    const entry = {
      userId: userId, name: name, color: color,
      elementId: elementId, slide: slide, overlay: null
    };
    cursors.set(userId, entry);
    paintCursor(entry);
  }

  function showSelection(userId, name, color, ids, slide) {
    removeUser(userId);
    const entry = {
      userId: userId, name: name, color: color,
      ids: ids.slice(), elementId: ids[0], slide: slide, overlays: []
    };
    selections.set(userId, entry);
    paintSelection(entry);
  }

  // A slide switch replaces the canvas DOM, detaching every remote overlay.
  // Keep the remembered peer targets and repaint them onto the new canvas so
  // following a peer shows their outline immediately without another click.
  function repaint() {
    cursors.forEach(paintCursor);
    selections.forEach(paintSelection);
  }

  function clearTyping(userId) {
    const t = typings.get(userId);
    if (t && t.pill && t.pill.parentNode) t.pill.parentNode.removeChild(t.pill);
    typings.delete(userId);
  }

  function showTyping(userId, name, color, elementId) {
    clearTyping(userId);
    const el = elById(elementId);
    if (!el) return;
    const pill = document.createElement("div");
    pill.className = "sl-remote-typing";
    pill.dataset.userId = userId;
    pill.setAttribute("aria-hidden", "true");
    pill.textContent = tr("collab-typing-one", "{ $name } is typing…", { name: name });
    pill.style.cssText =
      "position:absolute;top:-20px;left:0;padding:2px 8px;font-size:11px;line-height:16px;" +
      "font-style:italic;color:var(--id-gray-100);background:" + color + ";border-radius:999px;" +
      "white-space:nowrap;pointer-events:none;box-shadow:0 2px 6px color-mix(in srgb, var(--id-ink) 45%, transparent);z-index:7;";
    el.appendChild(pill);
    typings.set(userId, { pill: pill, elementId: elementId });
  }

  function presenceColor() {
    const T = window.GBIdentityTokens;
    return T && typeof T.color === "function" ? T.color("accent") || "currentColor" : "currentColor";
  }

  window.SlidesPresence = {
    cursor: function (msg) {
      var A = window.GBCollabAudience;
      if (A && !A.cursorAllowed(A.current())) { if (msg) removeUser(msg.user_id); return; }
      if (!msg || !msg.element_id) { if (msg) removeUser(msg.user_id); return; }
      showCursor(msg.user_id, msg.user_name || "User", msg.user_color || presenceColor(), msg.element_id, msg.slide_index);
    },

    selection: function (msg) {
      var A = window.GBCollabAudience;
      if (A && !A.selectionAllowed(A.current())) { if (msg) removeUser(msg.user_id); return; }
      if (!msg || !msg.data) { if (msg) removeUser(msg.user_id); return; }
      let data = msg.data;
      if (typeof data === "string") {
        try { data = JSON.parse(data); } catch (_) { data = null; }
      }
      const ids = data && Array.isArray(data.element_ids)
        ? data.element_ids.filter(function (id) { return typeof id === "string" && id; })
        : [];
      if (!ids.length) { removeUser(msg.user_id); return; }
      const slide = typeof data.slide_index === "number" ? data.slide_index : msg.slide_index;
      showSelection(msg.user_id, msg.user_name || "User", msg.user_color || presenceColor(), ids, slide);
    },

    typing: function (msg) {
      var A = window.GBCollabAudience;
      if (A && !A.typingAllowed(A.current())) { if (msg) clearTyping(msg.user_id); return; }
      if (!msg || !msg.element_id) return;
      showTyping(msg.user_id, msg.user_name || "User", msg.user_color || presenceColor(), msg.element_id);
    },

    clearTyping: clearTyping,

    sync: function (users) {
      const A = window.GBCollabAudience;
      const safe = A ? A.visibleUsers(A.current(), users || []) : (users || []);
      const prev = new Set(onlineUsers.map(function (u) { return u.user_id; }));
      onlineUsers = safe;
      const active = new Set(onlineUsers.map(function (u) { return u.user_id; }));
      cursors.forEach(function (_, id) { if (!active.has(id)) removeCursor(id); });
      selections.forEach(function (_, id) { if (!active.has(id)) removeSelection(id); });
      typings.forEach(function (_, id) { if (!active.has(id)) clearTyping(id); });
      if (announcedOnce) {
        onlineUsers.forEach(function (u) {
          if (!prev.has(u.user_id) && window.GBCollabA11y) {
            window.GBCollabA11y.announce(tr("collab-collaborator-joined", "{ $name } joined", {
              name: u.user_name || tr("collab-audience-participant", "Participant")
            }));
          }
        });
      }
      announcedOnce = true;
    },

    list: function () {
      return onlineUsers.slice();
    },

    follow: function (userId) {
      const A = window.GBCollabAudience;
      if (A && !A.followAllowed(A.current())) return;
      const c = cursors.get(userId) || selections.get(userId);
      if (!c) return;
      const reveal = function (remaining) {
        repaint();
        const el = elById(c.elementId);
        if (el && el.scrollIntoView) {
          el.scrollIntoView({ behavior: "smooth", block: "center" });
          return;
        }
        if (remaining > 0) setTimeout(function () { reveal(remaining - 1); }, 250);
      };
      const thumb = c.slide !== undefined && c.slide !== null
        ? document.querySelector('.sl-thumb[data-slide="' + c.slide + '"]')
        : null;
      if (thumb && !elById(c.elementId)) {
        thumb.click();
        reveal(24);
        return;
      }
      reveal(0);
    },

    repaint: repaint,

    clearAll: function () {
      cursors.forEach(function (_, id) { removeCursor(id); });
      selections.forEach(function (_, id) { removeSelection(id); });
      typings.forEach(function (_, id) { clearTyping(id); });
      onlineUsers = [];
    }
  };
})();
