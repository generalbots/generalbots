"use strict";
(function (window) {
  function t(key, fallback) {
    return window.gbT ? window.gbT(key, fallback) : fallback;
  }

  var panel = null;
  var trigger = null;

  function build() {
    if (panel && panel.parentNode) return panel;
    panel = document.createElement("div");
    panel.id = "gb-follow-panel";
    panel.className = "gb-follow-panel";
    panel.setAttribute("role", "menu");
    panel.setAttribute("aria-label", t("collab-follow-title", "Collaborators and follow"));
    panel.style.cssText =
      "position:fixed;top:0;left:0;display:none;background:var(--id-surface-solid);border:1px solid var(--id-line);" +
      "border-radius:var(--id-radius-sm);padding:6px;z-index:var(--z-blocker);min-width:200px;max-height:320px;overflow-y:auto;" +
      "box-shadow:var(--id-shadow-float);";
    document.body.appendChild(panel);
    return panel;
  }

  function render(getPresence) {
    var p = build();
    p.innerHTML = "";
    var list = [];
    try { list = (getPresence && getPresence().list()) || []; } catch (_) { window.gbLogError ? gbLogError(_, "render") : console.error("render", _); }
    var A = window.GBCollabAudience;
    var pol = A ? A.current() : null;
    var total = list.length;
    var follow = !A || A.followAllowed(pol);
    if (A) list = A.visibleUsers(pol, list);

    var header = document.createElement("div");
    header.textContent = window.gbT
      ? window.gbT("collab-collaborators", "Collaborators (" + total + ")", { count: total })
      : "Collaborators (" + total + ")";
    header.style.cssText = "color:var(--id-muted);font-size:11px;font-weight:600;padding:4px 8px;";
    p.appendChild(header);

    if (!list.length) {
      var empty = document.createElement("div");
      empty.textContent = t("collab-no-one-else", "No one else is here");
      empty.style.cssText = "color:var(--id-muted);font-size:12px;padding:8px;";
      p.appendChild(empty);
      return;
    }
    list.forEach(function (u) {
      var row = document.createElement("div");
      row.setAttribute("role", "menuitem");
      row.setAttribute("tabindex", "0");
      row.style.cssText =
        "display:flex;align-items:center;gap:8px;padding:6px 8px;border-radius:var(--id-radius-sm);" +
        "cursor:pointer;color:var(--id-ink);font-size:13px;";
      row.addEventListener("mouseenter", function () { row.style.background = "var(--id-fill)"; });
      row.addEventListener("mouseleave", function () { row.style.background = ""; });

      var dot = document.createElement("span");
      dot.style.cssText =
        "width:10px;height:10px;border-radius:50%;flex-shrink:0;background:" +
        (u.user_color || u.color || "var(--id-accent)") + ";";
      var name = document.createElement("span");
      name.textContent = u.user_name || u.name || u.user_id;
      row.appendChild(dot);
      row.appendChild(name);
      if (follow) {
        var hint = document.createElement("span");
        hint.textContent = "→";
        hint.setAttribute("aria-hidden", "true");
        hint.style.cssText = "margin-left:auto;color:var(--id-muted);font-size:12px;";
        row.appendChild(hint);
        var followUser = function () {
          try { getPresence().follow(u.user_id); } catch (_) { window.gbLogError ? gbLogError(_, "render") : console.error("render", _); }
          hide();
        };
        row.addEventListener("click", followUser);
        row.addEventListener("keydown", function (event) {
          if (event.key !== "Enter" && event.key !== " ") return;
          event.preventDefault();
          followUser();
        });
      }
      p.appendChild(row);
    });
  }

  function firstRow(panel) {
    var row = panel.querySelector('[role="menuitem"]');
    if (row) return row;
    for (var i = 0; i < panel.children.length; i += 1) {
      if (panel.children[i].getAttribute("role") === "menuitem") return panel.children[i];
    }
    return null;
  }

  function show(button, getPresence) {
    var p = build();
    trigger = button || null;
    render(getPresence);
    var r = button.getBoundingClientRect();
    p.style.display = "block";
    p.style.top = Math.min(r.bottom + 6, window.innerHeight - 220) + "px";
    p.style.left = Math.max(8, r.right - 200) + "px";
    var first = firstRow(p);
    if (first && typeof first.focus === "function") first.focus();
  }

  function hide() {
    if (!panel) return;
    panel.style.display = "none";
    if (trigger && typeof trigger.focus === "function" && document.activeElement &&
        panel.contains(document.activeElement)) trigger.focus();
  }

  function toggle(button, getPresence) {
    if (panel && panel.style.display === "block") hide();
    else show(button, getPresence);
  }

  document.addEventListener("click", function (e) {
    if (panel && panel.style.display === "block" && !panel.contains(e.target)) hide();
  });

  window.GBCollabFollow = { toggle: toggle, hide: hide };
})(window);
