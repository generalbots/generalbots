"use strict";
(function () {
  const cursors = new Map();  
  const typings = new Map();  
  let onlineUsers = [];       
  let announcedOnce = false;  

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

  function removeCursor(userId) {
    const c = cursors.get(userId);
    if (c && c.overlay && c.overlay.parentNode) c.overlay.parentNode.removeChild(c.overlay);
    cursors.delete(userId);
  }

  function showCursor(userId, name, color, elementId, slide) {
    removeCursor(userId);
    const entry = { overlay: null, elementId: elementId, slide: slide };
    cursors.set(userId, entry);
    const el = elById(elementId);
    if (!el) return;
    const overlay = document.createElement("div");
    overlay.className = "sl-remote-cursor";
    overlay.style.cssText =
      "position:absolute;inset:0;border:2px solid " + color + ";border-radius:2px;" +
      "pointer-events:none;z-index:6;box-shadow:0 0 0 1px color-mix(in srgb, var(--id-surface-solid) 20%, transparent);";
    const tag = document.createElement("div");
    tag.textContent = name;
    tag.style.cssText =
      "position:absolute;top:-18px;left:0;padding:1px 6px;font-size:10px;line-height:14px;" +
      "font-weight:600;color:var(--id-surface-solid);background:" + color + ";border-radius:3px 3px 3px 0;" +
      "white-space:nowrap;pointer-events:none;box-shadow:0 1px 2px color-mix(in srgb, var(--id-ink) 40%, transparent);";
    overlay.appendChild(tag);
    el.appendChild(overlay);
    entry.overlay = overlay;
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
    pill.textContent = name + " is typing…";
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
      if (A && !A.cursorAllowed(A.current())) { if (msg) removeCursor(msg.user_id); return; }
      if (!msg || !msg.element_id) { if (msg) removeCursor(msg.user_id); return; }
      showCursor(msg.user_id, msg.user_name || "User", msg.user_color || presenceColor(), msg.element_id, msg.slide_index);
    },

    selection: function (msg) {
      var A = window.GBCollabAudience;
      if (A && !A.selectionAllowed(A.current())) { if (msg) removeCursor(msg.user_id); return; }
      if (!msg || !msg.data) return;
      const ids = Array.isArray(msg.data.element_ids) ? msg.data.element_ids : [];
      if (!ids.length) { removeCursor(msg.user_id); return; }
      showCursor(msg.user_id, msg.user_name || "User", msg.user_color || presenceColor(), ids[0], msg.slide_index);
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
      typings.forEach(function (_, id) { if (!active.has(id)) clearTyping(id); });
      if (announcedOnce) {
        onlineUsers.forEach(function (u) {
          if (!prev.has(u.user_id) && window.GBCollabA11y) {
            window.GBCollabA11y.announce((u.user_name || "A collaborator") + " joined");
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
      const c = cursors.get(userId);
      if (!c) return;
      const reveal = function (remaining) {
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

    clearAll: function () {
      cursors.forEach(function (_, id) { removeCursor(id); });
      typings.forEach(function (_, id) { clearTyping(id); });
    }
  };
})();
