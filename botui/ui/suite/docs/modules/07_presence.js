"use strict";
(function () {
  const cursors = new Map();      
  const selections = new Map();   
  let onlineUsers = [];           
  let announcedOnce = false;      
  let overlay = null;
  let rafId = null;

  function tr(key, fallback, params) {
    var text = fallback;
    if (window.gbT) {
      try { text = window.gbT(key, fallback, params) || fallback; } catch (_) { text = fallback; }
    }
    if (params) Object.keys(params).forEach(function (name) {
      text = String(text).replace(new RegExp("\\{\\s*\\$?" + name + "\\s*\\}", "g"), params[name]);
    });
    return text;
  }

  function getArticle() {
    return document.querySelector("article[contenteditable]");
  }

  function ensureOverlay() {
    if (overlay && overlay.parentNode) return overlay;
    overlay = document.createElement("div");
    overlay.className = "docs-presence-overlay";
    overlay.setAttribute("aria-hidden", "true");
    overlay.style.cssText =
      "position:fixed;inset:0;pointer-events:none;z-index:60;overflow:hidden;";
    document.body.appendChild(overlay);
    return overlay;
  }

  function resolveRange(root, start, end) {
    var doc = root.ownerDocument || document;
    var walker = doc.createTreeWalker(root, NodeFilter.SHOW_TEXT, null);
    var current = 0;
    var startNode = null, startOffset = 0;
    var endNode = null, endOffset = 0;
    var node;
    while ((node = walker.nextNode())) {
      var len = node.nodeValue.length;
      var nodeStart = current;
      var nodeEnd = current + len;
      if (startNode === null && start >= nodeStart && start <= nodeEnd) {
        startNode = node;
        startOffset = start - nodeStart;
      }
      if (endNode === null && end >= nodeStart && end <= nodeEnd) {
        endNode = node;
        endOffset = end - nodeStart;
      }
      if (startNode && endNode) break;
      current = nodeEnd;
    }
    if (!startNode) return null;
    if (!endNode) { endNode = startNode; endOffset = startOffset; }
    var range = doc.createRange();
    try {
      range.setStart(startNode, startOffset);
      range.setEnd(endNode, endOffset);
    } catch (e) { return null; }
    return range;
  }

  function buildTag(name, color) {
    var tag = document.createElement("div");
    tag.className = "docs-presence-tag";
    tag.setAttribute("aria-hidden", "true");
    tag.textContent = name;
    tag.style.cssText =
      "position:absolute;top:-20px;left:0;padding:1px 6px;font-size: var(--id-text-xs);line-height:16px;" +
      "font-weight:600;color:var(--id-surface-solid);background:" + color + ";border-radius:3px 3px 3px 0;" +
      "white-space:nowrap;box-shadow:0 1px 2px color-mix(in srgb, var(--id-overlay) 40%, transparent);";
    return tag;
  }

  function render() {
    var article = getArticle();
    var layer = ensureOverlay();
    layer.innerHTML = "";
    if (!article) return;

    cursors.forEach(function (info, userId) {
      var range = resolveRange(article, info.position, info.position);
      if (!range) return;
      var rect = range.getBoundingClientRect();
      var caret = document.createElement("div");
      caret.className = "docs-presence-caret";
      caret.dataset.userId = userId;
      caret.setAttribute("aria-hidden", "true");
      caret.style.cssText =
        "position:absolute;width:2px;height:" + Math.max(14, rect.height || 18) + "px;" +
        "background:" + info.color + ";";
      caret.style.left = rect.left + "px";
      caret.style.top = rect.top + "px";
      caret.appendChild(buildTag(info.name, info.color));
      layer.appendChild(caret);
    });

    selections.forEach(function (info, userId) {
      var range = resolveRange(article, info.start, info.end);
      if (!range) return;
      var rects = range.getClientRects();
      var name = info.name, color = info.color;
      for (var i = 0; i < rects.length; i++) {
        var r = rects[i];
        if (!r || (r.width < 1 && r.height < 1)) continue;
        var hl = document.createElement("div");
        hl.className = "docs-presence-selection";
        hl.dataset.userId = userId;
        hl.setAttribute("aria-hidden", "true");
        hl.style.cssText =
          "position:absolute;background:" + color + ";opacity:0.22;border-radius:1px;";
        hl.style.left = r.left + "px";
        hl.style.top = r.top + "px";
        hl.style.width = r.width + "px";
        hl.style.height = r.height + "px";
        if (i === 0) hl.appendChild(buildTag(name, color));
        layer.appendChild(hl);
      }
    });
  }

  function scheduleRender() {
    if (rafId) return;
    rafId = requestAnimationFrame(function () {
      rafId = null;
      render();
    });
  }

  function clearUser(userId) {
    cursors.delete(userId);
    selections.delete(userId);
    scheduleRender();
  }

  window.DocsPresence = {
    cursor: function (msg) {
      if (!msg) return;
      var A = window.GBCollabAudience;
      if (A && !A.cursorAllowed(A.current())) { cursors.delete(msg.user_id); scheduleRender(); return; }
      if (typeof msg.position !== "number") { cursors.delete(msg.user_id); scheduleRender(); return; }
      selections.delete(msg.user_id);
      cursors.set(msg.user_id, {
        name: msg.user_name || "User",
        color: msg.user_color || "var(--id-accent-text)",
        position: msg.position
      });
      scheduleRender();
    },

    selection: function (msg) {
      if (!msg) return;
      var A = window.GBCollabAudience;
      if (A && !A.selectionAllowed(A.current())) { selections.delete(msg.user_id); scheduleRender(); return; }
      var sel = null;
      try { sel = typeof msg.content === "string" ? JSON.parse(msg.content) : (msg.content || null); }
      catch (e) { sel = null; }
      if (!sel || typeof sel.start !== "number" || typeof sel.end !== "number") {
        selections.delete(msg.user_id);
        scheduleRender();
        return;
      }
      if (sel.start === sel.end) {
        selections.delete(msg.user_id);
        cursors.set(msg.user_id, {
          name: msg.user_name || "User",
          color: msg.user_color || "var(--id-accent-text)",
          position: sel.start
        });
        scheduleRender();
        return;
      }
      cursors.delete(msg.user_id);
      selections.set(msg.user_id, {
        name: msg.user_name || "User",
        color: msg.user_color || "var(--id-accent-text)",
        start: Math.min(sel.start, sel.end),
        end: Math.max(sel.start, sel.end)
      });
      scheduleRender();
    },

    sync: function (users) {
      var A = window.GBCollabAudience;
      var pol = A ? A.current() : null;
      var safe = A ? A.visibleUsers(pol, users || []) : (users || []);
      var prev = new Set(onlineUsers.map(function (u) { return u.user_id; }));
      onlineUsers = safe;
      var active = new Set(onlineUsers.map(function (u) { return u.user_id; }));
      cursors.forEach(function (_, id) { if (!active.has(id)) cursors.delete(id); });
      selections.forEach(function (_, id) { if (!active.has(id)) selections.delete(id); });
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
      scheduleRender();
    },

    list: function () {
      return onlineUsers.slice();
    },

    follow: function (userId) {
      var A = window.GBCollabAudience;
      if (A && !A.followAllowed(A.current())) return;
      var info = cursors.get(userId) || selections.get(userId);
      var article = getArticle();
      if (!article) return;
      var position = info ? info.position : null;
      if (typeof position !== "number" && info && typeof info.start === "number") position = info.start;
      if (typeof position !== "number") return;
      var range = resolveRange(article, position, position);
      if (!range) return;
      var node = range.startContainer;
      var el = node && node.nodeType === 3 ? node.parentNode : node;
      if (el && el.scrollIntoView) el.scrollIntoView({ behavior: "smooth", block: "center" });
    },

    clearAll: function () {
      cursors.clear();
      selections.clear();
      scheduleRender();
    },

    clearUser: clearUser
  };

  function bindScroll() {
    var content = document.getElementById("docs-content");
    if (content) content.addEventListener("scroll", scheduleRender, { passive: true });
    window.addEventListener("resize", scheduleRender);
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", bindScroll);
  } else {
    bindScroll();
  }
})();
