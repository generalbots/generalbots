"use strict";
/*
 * Standalone Docs and Sheets are also served inside the desktop shell, where
 * the security bootstrap is already loaded. Direct navigation skips
 * desktop.html, so without this guard the app had no GBSecurity/GBSession:
 * fetch writes lacked the CSRF header and HTMX fragments answered 403.
 */
(function (window, document) {
  if (window.GBSecurity) return;
  if (!window.GBThemeState) {
    document.write('<link rel="stylesheet" href="/suite/css/standalone-layout-tokens.css">');
    document.write('<script src="/suite/identity/theme.js?v=2" data-suite-appearance><\/script>');
    document.write('<script src="/suite/identity/accent.js?v=2"><\/script>');
    document.write('<script>if(window.GBThemeState){window.GBThemeState.boot();}<\/script>');
  }
  var scripts = [
    "/suite/js/security-bootstrap/01_tokens.js",
    "/suite/js/security-bootstrap/01a_token_storage.js?v=1",
    "/suite/js/security-bootstrap/02_interceptors.js?v=10",
    "/suite/js/security-bootstrap/99_init.js?v=10"
  ];
  for (var i = 0; i < scripts.length; i++) {
    document.write('<script src="' + scripts[i] + '"><\/script>');
  }
})(window, document);
