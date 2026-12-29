"use strict";

/* #4763 — install the deterministic album only for the dedicated sample user.
 * The source photos are real Drive objects; this is just the app's documented
 * browser-local membership fixture, never a fallback for another account. */
(function (window) {
  var SAMPLE_USER_ID = "70000000-0000-0000-0000-000000000010";
  var SAMPLE_PREFIX = "users/" + SAMPLE_USER_ID;
  var fixture = {
    id: "album-sample-4763",
    members: [
      { path: SAMPLE_PREFIX + "/photos/sample-blue.png", name: "sample-blue.png" },
      { path: SAMPLE_PREFIX + "/photos/sample-orange.png", name: "sample-orange.png" },
      { path: SAMPLE_PREFIX + "/photos/sample-green.png", name: "sample-green.png" },
    ],
    createdAt: "2026-01-01T00:00:00.000Z",
    updatedAt: "2026-01-01T00:00:00.000Z",
  };

  function seed() {
    var session = window.__GB_SESSION__;
    if (!session || !session.is_authenticated || String(session.user_id) !== SAMPLE_USER_ID ||
        !window.GBPhotosAlbums || typeof window.GBPhotosAlbums.seedFixture !== "function") return;
    var name = window.gbT ? window.gbT("photos-fixture-album", "Sample Highlights") : "Sample Highlights";
    window.GBPhotosAlbums.seedFixture(Object.assign({}, fixture, { name: name }));
  }

  // Register the album store's session listener first so it loads the new
  // user's albums before the fixture checks membership or writes to storage.
  if (window.GBPhotosAlbums && typeof window.GBPhotosAlbums.init === "function") {
    window.GBPhotosAlbums.init();
  }
  window.GBPhotosSampleFixtureSeed = seed;
  window.addEventListener("gb:session:ready", seed);
  if (window.GBPhotosSession && window.GBPhotosSession.ready) window.GBPhotosSession.ready.then(seed);
})(window);
