"use strict";
/* Slides advanced module: 05_presence — remote collaborator cursors + typing.
 *
 * The slides WebSocket already broadcasts cursor/selection/typing messages with
 * the real user id/name/color, but the frontend never rendered them. This
 * module draws a colored outline + name tag on the element each remote user is
 * focused on, and a small "is typing…" pill while they edit a text element.
 *
 * Public API (window.SlidesPresence):
 *   cursor(msg)      — outline + name tag on a remote user's focused element
 *   selection(msg)   — same, from a selection message (first element)
 *   typing(msg)      — show a "typing" pill on the element
 *   clearTyping(id)  — hide the typing pill for a user
 *   sync(users)      — drop overlays for users no longer present
 *   clearAll()       — remove every overlay
 */
(function () {
  const cursors = new Map(); // userId -> { overlay, elementId }
  const typings = new Map(); // userId -> { pill, elementId }
  let onlineUsers = [];      // most recent presence snapshot
  let announcedOnce = false; // skip the initial snapshot (includes self)

  // #3055 — the canvas and the thumbnail rail both carry [data-id], and the
  // rail sits earlier in the DOM: querying document-wide put every remote
  // outline on the thumbnail instead of the live slide.
  function elById(id) {
    if (!id) return null;
    const inCanvas = document.querySelector('#slide-canvas [data-id="' + id + '"]');
    if (inCanvas) return inCanvas;
    return document.querySelector('#slides-content [data-id="' + id + '"]');
  }

  function removeCursor(userId) {
    const c = cursors.get(userId);
    if (c && c.overlay && c.overlay.parentNode) c.overlay.parentNode.removeChild(c.overlay);
    cursors.delete(userId);
  }

  function showCursor(userId, name, color, elementId, slide) {
    removeCursor(userId);
    // Remember the peer's target even when it lives on another slide: follow
    // needs it, and the overlay is drawn on the next visit to that slide.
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

  /* Fallback cursor colour: the active identity accent, never a fixed blue. */
  function presenceColor() {
    const T = window.GBIdentityTokens;
    return T && typeof T.color === "function" ? T.color("accent") || "currentColor" : "currentColor";
  }

  window.SlidesPresence = {
    cursor: function (msg) {
      if (!msg || !msg.element_id) { if (msg) removeCursor(msg.user_id); return; }
      showCursor(msg.user_id, msg.user_name || "User", msg.user_color || presenceColor(), msg.element_id, msg.slide_index);
    },

    selection: function (msg) {
      if (!msg || !msg.data) return;
      const ids = Array.isArray(msg.data.element_ids) ? msg.data.element_ids : [];
      if (!ids.length) { removeCursor(msg.user_id); return; }
      // Single-select canvas: anchor on the first selected element.
      showCursor(msg.user_id, msg.user_name || "User", msg.user_color || presenceColor(), ids[0], msg.slide_index);
    },

    typing: function (msg) {
      if (!msg || !msg.element_id) return;
      showTyping(msg.user_id, msg.user_name || "User", msg.user_color || presenceColor(), msg.element_id);
    },

    clearTyping: clearTyping,

    sync: function (users) {
      const prev = new Set(onlineUsers.map(function (u) { return u.user_id; }));
      onlineUsers = users || [];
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

    // #3055 — follow used to scroll only the thumbnail rail. It now opens the
    // peer's slide first (thumbnails are the slide-navigation control) and then
    // brings the peer's element into view on the canvas.
    follow: function (userId) {
      const c = cursors.get(userId);
      if (!c) return;
      // The slide fragment is fetched over htmx, so the element can take a few
      // seconds to appear; poll a bounded number of times instead of guessing.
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
