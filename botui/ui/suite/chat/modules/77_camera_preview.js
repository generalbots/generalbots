"use strict";

(function () {
  var READY_EVENTS = ["loadedmetadata", "loadeddata", "canplay", "playing"];

  function videoReady(video) {
    return !!video && video.videoWidth > 0 && video.videoHeight > 0;
  }

  function watch(video, options) {
    var settings = options || {};
    var timeoutMs = settings.timeoutMs > 0 ? settings.timeoutMs : 6000;
    var pollMs = settings.pollMs > 0 ? settings.pollMs : 250;
    var poll = null;
    var deadline = null;
    var frameCallback = null;
    var settled = false;
    var finish = null;

    function cleanup() {
      if (poll) clearTimeout(poll);
      if (deadline) clearTimeout(deadline);
      poll = null;
      deadline = null;
      READY_EVENTS.forEach(function (name) {
        video.removeEventListener(name, probe);
      });
      if (frameCallback !== null && typeof video.cancelVideoFrameCallback === "function") {
        video.cancelVideoFrameCallback(frameCallback);
      }
      frameCallback = null;
    }

    function stop(ready) {
      if (settled) return;
      settled = true;
      cleanup();
      finish(ready);
    }

    function probe() {
      if (settled) return;
      if (videoReady(video)) stop(true);
    }

    function tick() {
      poll = null;
      if (settled) return;
      if (videoReady(video)) {
        stop(true);
        return;
      }
      poll = setTimeout(tick, pollMs);
    }

    var promise = new Promise(function (resolve) {
      finish = resolve;
    });

    READY_EVENTS.forEach(function (name) {
      video.addEventListener(name, probe);
    });

    if (typeof video.requestVideoFrameCallback === "function") {
      try {
        frameCallback = video.requestVideoFrameCallback(function () {
          frameCallback = null;
          probe();
        });
      } catch (e) {
        frameCallback = null;
      }
    }

    poll = setTimeout(tick, pollMs);
    deadline = setTimeout(function () {
      stop(videoReady(video));
    }, timeoutMs);

    return {
      promise: promise,
      cancel: function () {
        stop(false);
      },
    };
  }

  window.GBCameraPreview = { watch: watch, videoReady: videoReady };
})();
