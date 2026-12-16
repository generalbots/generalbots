"use strict";

/* #3706 — keep the composer's primary row at four actions.
   Static secondary tools (camera, read aloud, continuous voice) already live
   inside #chatControlsPanel in the markup. The modules that mount later add
   Drive, Help and usage/Fast to the form; this controller moves those into the
   same overflow surface without cloning them, so their existing ids, handlers
   and accessible names stay intact. Help prefers the conversation menu. */
(function () {
  if (window.GBComposerActions) return;

  var MORE_ID = "composerMoreActions";
  var started = false;
  var observer = null;

  function moreHost() {
    return document.getElementById(MORE_ID);
  }

  function panel() {
    return document.getElementById("chatControlsPanel");
  }

  function move(node, host, className) {
    if (!node || !host) return false;
    if (className) node.classList.add(className);
    if (node.parentNode !== host) host.appendChild(node);
    return true;
  }

  function placeDrive() {
    var button = document.getElementById("driveAttachBtn");
    var host = moreHost();
    if (!button || !host) return;
    move(button, host, "composer-more-item");
  }

  function placeHelp() {
    var help = document.getElementById("gbChatHelpBtn");
    if (!help) return;
    var menu = document.getElementById("chatConversationMenu");
    if (menu) {
      if (help.parentNode !== menu) {
        help.classList.add("gb-chat-conversation-help");
        help.setAttribute("role", "menuitem");
        if (help.dataset.gbMenuLabel !== "1") {
          help.textContent = help.getAttribute("aria-label") || help.title || "";
          help.dataset.gbMenuLabel = "1";
        }
        var danger = menu.querySelector('[data-action="delete"]');
        menu.insertBefore(help, danger || null);
      }
      return;
    }
    move(help, moreHost(), "composer-more-item");
  }

  function placeMeta() {
    var meta = document.getElementById("gbParityComposerMeta");
    var host = panel();
    if (!meta || !host) return;
    if (meta.parentNode !== host) host.appendChild(meta);
    meta.classList.add("composer-more-meta");
  }

  /* Chat owns one Stop in the Send slot (#stopBtn). An older helper still
     creates a second #gbChatStopBtn in the form; keep the element and its
     handler, but keep the duplicate out of the new grid. */
  function retireDuplicateStop() {
    var duplicate = document.getElementById("gbChatStopBtn");
    if (!duplicate) return;
    duplicate.hidden = true;
    duplicate.style.display = "none";
    duplicate.setAttribute("aria-hidden", "true");
  }

  function sync() {
    placeDrive();
    placeHelp();
    placeMeta();
    retireDuplicateStop();
  }

  function start() {
    if (started) return;
    started = true;
    sync();
    if (typeof MutationObserver !== "function") return;
    var root = document.getElementById("chat-app") || document.body;
    if (!root) return;
    observer = new MutationObserver(function () { sync(); });
    observer.observe(root, { childList: true, subtree: true });
  }

  window.GBComposerActions = { sync: sync };

  window.addEventListener("gb-chat-ready", sync);
  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", start);
  } else {
    start();
  }
})();
