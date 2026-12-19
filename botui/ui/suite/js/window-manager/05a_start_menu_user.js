(function (window) {
  "use strict";
  // #4126 — the launcher footer used to render a literal `U` and the generic
  // translated "User" for every signed-in account, so two desktop profiles
  // were indistinguishable right above the logout action. The footer now
  // reads the same reactive identity the desktop rail uses
  // (`/api/auth/me` via `window.updateLoginButton` -> `gb:user-profile`) and
  // resolves, in order: the profile display name, first+last name, username,
  // the email local part. A generic label survives only while the identity
  // has not resolved yet.
  var WM = window.__GBWindowManager || null;
  var snapshot = null;

  function text(value) {
    return String(value == null ? "" : value).replace(/\s+/g, " ").trim();
  }

  function escapeHtml(value) {
    return String(value == null ? "" : value).replace(/[&<>"']/g, function (ch) {
      return { "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[ch];
    });
  }

  function graphemes(value) {
    var raw = text(value);
    if (!raw) return [];
    try {
      if (typeof Intl !== "undefined" && Intl.Segmenter) {
        var segmenter = new Intl.Segmenter("und", { granularity: "grapheme" });
        return Array.from(segmenter.segment(raw), function (part) { return part.segment; });
      }
    } catch (e) {
      return Array.from(raw);
    }
    return Array.from(raw);
  }

  function capitalize(word) {
    var parts = graphemes(word);
    if (!parts.length) return "";
    return parts[0].toUpperCase() + parts.slice(1).join("");
  }

  // Up to two initials so similar accounts ("Ana Silva" / "Ana Souza") still
  // differ in the 32 px avatar. Grapheme-aware, so an emoji or a composed
  // accent is never split in half.
  function initialsOf(value) {
    var words = text(value).split(" ").filter(Boolean);
    if (!words.length) return "";
    var first = graphemes(words[0])[0] || "";
    var last = words.length > 1 ? (graphemes(words[words.length - 1])[0] || "") : "";
    return (first + last).toUpperCase();
  }

  function humanize(value) {
    return text(value).split(/[._\-+\s@]+/).filter(Boolean).map(capitalize).join(" ");
  }

  function fromEmail(email) {
    var local = text(email).split("@")[0];
    if (!local) return "";
    return humanize(local);
  }

  function displayName(user) {
    if (!user) return "";
    var joined = text([text(user.first_name), text(user.last_name)].join(" "));
    return text(user.display_name) || joined || text(user.name) || humanize(user.username) || fromEmail(user.email);
  }

  function fallbackLabel() {
    return window.gbT ? window.gbT("start-menu-user", "User") : "User";
  }

  function model(user) {
    var resolved = displayName(user);
    var name = resolved || fallbackLabel();
    return {
      name: name,
      initials: initialsOf(name),
      email: text(user && user.email),
      resolved: !!resolved,
    };
  }

  function current() {
    return model(snapshot);
  }

  function footerHTML() {
    var who = current();
    var label = escapeHtml(who.name);
    return '<div class="start-menu-user" role="group" aria-label="' + label + '" title="' + label + '">' +
      '<div class="start-menu-avatar" id="startMenuAvatar" aria-hidden="true">' + escapeHtml(who.initials) + '</div>' +
      '<div class="start-menu-user-name" id="startMenuUserName">' + label + '</div>' +
      '</div>';
  }

  function paint() {
    var who = current();
    var avatar = window.document.getElementById("startMenuAvatar");
    if (avatar) avatar.textContent = who.initials;
    var name = window.document.getElementById("startMenuUserName");
    if (name) name.textContent = who.name;
    var host = window.document.querySelector(".start-menu-user");
    if (host) {
      host.setAttribute("aria-label", who.name);
      host.setAttribute("title", who.name);
    }
  }

  function setUser(user) {
    snapshot = user || null;
    paint();
  }

  // The rail owns the request (single-flight per token), so the launcher never
  // adds a second /api/auth/me site: it asks the rail to revalidate and then
  // paints from the `gb:user-profile` event.
  function ensure() {
    fitMobileMenu();
    if (!snapshot && window.GBUserProfile) setUser(window.GBUserProfile);
    if (snapshot) return;
    if (typeof window.updateLoginButton !== "function") return;
    try {
      window.updateLoginButton();
    } catch (e) {
      window.gbLogError ? window.gbLogError(e, "startMenuUserEnsure")
        : console.error("startMenuUserEnsure", e);
    }
  }

  // #4327 — openStartMenu positions the launcher from the taskbar anchor
  // using desktop measurements; on a handset the CSS pins it edge-to-edge to
  // the bottom, so drop the inline left/top before paint.
  function fitMobileMenu() {
    if (typeof window.matchMedia !== "function" ||
        !window.matchMedia("(max-width: 768px)").matches) return;
    var menu = window.document.getElementById("startMenu");
    if (!menu) return;
    menu.style.removeProperty("position");
    menu.style.removeProperty("left");
    menu.style.removeProperty("top");
    menu.style.removeProperty("margin");
  }

  function onProfile(event) {
    var detail = event && event.detail ? event.detail : null;
    setUser(detail ? detail.user : window.GBUserProfile);
  }

  // An account switch re-issues the identity; drop the previous name first so
  // the footer can never keep showing the account that just signed out. The
  // rail answers with `gb:user-profile`, which repaints this footer.
  function onSessionReady() {
    if (snapshot) setUser(null);
  }

  window.GBStartMenuUser = {
    model: model,
    current: current,
    initialsOf: initialsOf,
    displayName: displayName,
    fromEmail: fromEmail,
    footerHTML: footerHTML,
    setUser: setUser,
    ensure: ensure,
  };

  if (WM) {
    WM.startMenuUserFooterHTML = footerHTML;
    WM.startMenuUserEnsure = ensure;
  }

  if (typeof window.addEventListener === "function") {
    window.addEventListener("gb:user-profile", onProfile);
    window.addEventListener("gb:session:ready", onSessionReady);
    window.addEventListener("resize", fitMobileMenu);
  }
})(window);
