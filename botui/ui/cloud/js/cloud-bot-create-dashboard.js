/* The dashboard owns browser storage. Creation still works if it is blocked. */
(function (root) {
  "use strict";
  var storage;
  try { storage = root.sessionStorage; } catch (_) { /* unavailable */ }
  root.GBBotCreate.init(root, storage);
})(window);
