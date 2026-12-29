"use strict";

(function (window, document) {
  if (window.GBPhotosSession) return;

  const securityScripts = [
    "/suite/js/security-bootstrap/01_tokens.js?v=10",
    "/suite/js/security-bootstrap/01a_token_storage.js?v=1",
    "/suite/js/security-bootstrap/02_interceptors.js?v=8",
    "/suite/js/security-bootstrap/99_init.js?v=8",
  ];

  function loadScript(src) {
    return new Promise(function (resolve, reject) {
      const script = document.createElement("script");
      script.src = src;
      script.onload = resolve;
      script.onerror = reject;
      document.head.appendChild(script);
    });
  }

  async function prepare() {
    if (!window.GBSecurity && !window.GBSession) {
      for (const script of securityScripts) await loadScript(script);
      // The first shared probe starts before the standalone transport can
      // attach a legacy readable credential. Give it one authenticated retry.
      await window.GBSession?.ready;
      if (window.GBSecurity?.getToken() && !window.GBSession?.isAuthenticated()) {
        await window.GBSession?.probe(null, true);
      }
    } else {
      await window.GBSession?.ready;
    }
  }

  function watch(root, reload) {
    let scope = window.GBPhotosAlbums?.storageKey();
    function update() {
      const next = window.GBPhotosAlbums?.storageKey();
      if (next === scope) return;
      scope = next;
      root.gbPhotosEditorBridge?.discard();
      root.gbPhotosLightbox?.close();
      root.gbPhotosAlbumPanel?.hideReview();
      window.GBPhotosSelection?.clear();
      reload();
    }
    window.addEventListener("gb:session:ready", update);
    window.addEventListener("gb:session:cleared", update);
    window.GBPhotosMedia?.bindDispose(root, function () {
      root.gbPhotosEditorBridge?.discard();
      window.removeEventListener("gb:session:ready", update);
      window.removeEventListener("gb:session:cleared", update);
    });
  }

  window.GBPhotosSession = { ready: prepare().catch(function () {}), watch: watch };
})(window, document);
