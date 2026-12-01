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