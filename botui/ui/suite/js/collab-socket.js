"use strict";
/* GBCollabSocket — the shared socket hygiene the collaboration transport
 * needs (#3012).
 *
 * A reconnect used to leave the previous socket open. The zombie kept
 * dispatching frames, so a remote edit was applied twice by every client
 * that had reconnected. This module owns the one decision — replace a
 * still-open socket before its successor opens — so `collab.js` stays under
 * the file-size ceiling and the rule is stated once.
 *
 * Public API (window.GBCollabSocket):
 *   closeIfOpen(socket) — close a connecting/open socket; ignore anything else
 */
(function (window) {
  var CONNECTING = 0;
  var OPEN = 1;

  function closeIfOpen(socket) {
    if (!socket) return;
    if (socket.readyState !== CONNECTING && socket.readyState !== OPEN) return;
    try {
      socket.close();
    } catch (_) {
      /* best effort: the socket is being replaced, so a close failure here
         costs nothing the successor would not already pay for */
    }
  }

  window.GBCollabSocket = { closeIfOpen: closeIfOpen };
})(window);

/* GBCollabRender — the pure DOM helpers the collaboration client renders with
 * (#2926), moved out of `collab.js` so that module stays under the 450-line
 * ceiling. Loaded before `collab.js` on every page that uses GBCollab, so the
 * module is ready when the client aliases it. None of these reach into the
 * client's closure state, so the move is behaviour-preserving.
 *
 * Public API (window.GBCollabRender):
 *   pickColor, el, avatar, escapeHtml, renderAvatars, renderTypingIndicator, tr
 */
(function (window) {
  function pickColor(seed) {
    const palette = [
      "#FF6B6B", "#4ECDC4", "#45B7D1", "#96CEB4", "#FFEAA7", "#DDA0DD",
      "#98D8C8", "#F7DC6F", "#BB8FCE", "#85C1E9", "#F1948A", "#82E0AA"
    ];
    let h = 0;
    for (let i = 0; i < seed.length; i++) h = (h * 31 + seed.charCodeAt(i)) | 0;
    return palette[Math.abs(h) % palette.length];
  }

  function el(tag, attrs, children) {
    const node = document.createElement(tag);
    if (attrs) for (const k in attrs) {
      if (k === "style" && typeof attrs[k] === "object") Object.assign(node.style, attrs[k]);
      else if (k === "class") node.className = attrs[k];
      else if (k === "html") node.innerHTML = attrs[k];
      else if (k.startsWith("on") && typeof attrs[k] === "function") node.addEventListener(k.slice(2), attrs[k]);
      else if (k === "data" && typeof attrs[k] === "object") {
        for (const dk in attrs[k]) node.dataset[dk] = attrs[k][dk];
      } else node.setAttribute(k, attrs[k]);
    }
    if (children) {
      const list = Array.isArray(children) ? children : [children];
      list.forEach(function (c) {
        if (c == null) return;
        node.appendChild(typeof c === "string" ? document.createTextNode(c) : c);
      });
    }
    return node;
  }

  function avatar(user, size) {
    const px = size || 28;
    const initial = (user.user_name || user.name || "?").trim().charAt(0).toUpperCase();
    return el("span", {
      class: "gb-collab-avatar", title: user.user_name || user.name || user.user_id,
      data: { userId: user.user_id, color: user.user_color || user.color },
      style: {
        display: "inline-flex", alignItems: "center", justifyContent: "center",
        width: px + "px", height: px + "px", borderRadius: "50%",
        background: user.user_color || user.color || "#3b82f6", color: "#fff",
        fontWeight: "600", fontSize: Math.max(10, Math.floor(px * 0.45)) + "px",
        marginLeft: "-6px", border: "2px solid #0f172a",
        boxShadow: "0 1px 3px rgba(0,0,0,0.4)", position: "relative"
      }, html: escapeHtml(initial)
    });
  }

  function escapeHtml(s) {
    return String(s).replace(/[&<>"']/g, function (c) {
      return ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c];
    });
  }

  function renderAvatars(container, users) {
    if (!container) return;
    container.innerHTML = "";
    if (!users || !users.length) return;
    const max = container.dataset.maxAvatars ? parseInt(container.dataset.maxAvatars, 10) : 5;
    const overflow = users.length - max;
    const visible = users.slice(0, max);
    visible.forEach(function (u) { container.appendChild(avatar(u)); });
    if (overflow > 0) container.appendChild(el("span", {
      class: "gb-collab-avatar gb-collab-overflow",
      style: {
        display: "inline-flex", alignItems: "center", justifyContent: "center",
        width: "28px", height: "28px", borderRadius: "50%",
        background: "#334155", color: "#f8fafc", fontSize: "11px", fontWeight: "600",
        marginLeft: "-6px", border: "2px solid #0f172a"
      }, html: "+" + overflow
    }));
    container.dataset.userCount = String(users.length);
  }

  // The suite loads window.i18n with t(key); a missing key falls back to the
  // English default supplied here. #2926 uses window.gbT for the status text.
  function tr(key, fallback, vars) {
    var text = fallback;
    if (window.i18n && typeof window.i18n.t === "function") {
      // #3012 — pass the variables to the catalogue: Fluent placeholders are
      // written `{ $name }`, which a caller-side `{name}` split never matched,
      // so the typing line rendered the raw placeholder.
      var value = window.i18n.t(key, vars);
      if (value && value !== key) text = value;
    }
    if (vars) Object.keys(vars).forEach(function (name) {
      var pattern = new RegExp("\\{\\s*\\$?" + name.replace(/[.*+?^${}()|[\]\\]/g, "\\$&") + "\\s*\\}", "g");
      text = text.replace(pattern, vars[name]);
    });
    return text;
  }
  function renderTypingIndicator(container, users) {
    if (!container) return;
    container.innerHTML = "";
    if (!users || !users.length) return;
    const names = users.slice(0, 3).map(function (u) { return escapeHtml(u.user_name || u.name); });
    // #2029 — the indicator was hardcoded Portuguese next to English chrome.
    const text = names.length === 1
      ? tr("collab-typing-one", "{name} is typing…", { name: names[0] })
      : names.length === 2
        ? tr("collab-typing-two", "{first} and {second} are typing…", { first: names[0], second: names[1] })
        : tr("collab-typing-many", "{name} and {count} others are typing…", { name: names[0], count: users.length - 1 });
    container.appendChild(el("div", { class: "gb-typing-text", style: { color: "#94a3b8", fontSize: "12px", padding: "4px 8px", fontStyle: "italic" }, html: text }));
  }
  window.GBCollabRender = {
    pickColor: pickColor,
    el: el,
    avatar: avatar,
    escapeHtml: escapeHtml,
    renderAvatars: renderAvatars,
    renderTypingIndicator: renderTypingIndicator,
    tr: tr
  };
})(window);
