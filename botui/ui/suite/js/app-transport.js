"use strict";
(function (window) {
  var classifications = {
    "chat": "stateful-exception",
    "drive": "stateful-exception",
    "browser": "stateful-exception",
    "clock-widget": "stateful-exception",
    "jukebox": "stateful-exception",
    "player": "stateful-exception",
    "calculator": "stateful-exception",
    "notes": "stateful-exception",
    "notepad": "stateful-exception",
    "photos": "stateful-exception",
    "timer": "stateful-exception",
    "weather": "stateful-exception",
    "integrations": "stateful-exception",
    "preview": "stateful-exception",
    "docs": "hybrid",
    "sheet": "hybrid",
    "slides": "hybrid",
    "tasks": "hybrid",
    "calendar": "hybrid",
    "paper": "htmx-first",
    "xrm": "htmx-first",
    "billing": "htmx-first",
    "products": "htmx-first",
    "vault": "htmx-first",
    "mail": "htmx-first"
  };
  window.GB_APP_TRANSPORT = Object.freeze(classifications);
})(window);
