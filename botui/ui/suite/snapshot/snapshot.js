"use strict";
(function () {
  var host = document.currentScript && document.currentScript.closest('[id^="window-body-"]');
  function root() { return (host || document).querySelector("#gb-snap-root"); }

  function t(key, fallback) {
    return typeof window.gbT === "function" ? window.gbT(key, fallback) : fallback;
  }

  function boot() {
    var box = root();
    if (!box || box.dataset.snapInit === "1") return;
    var dataUrl = null;

    var capture = box.querySelector("#gb-snap-capture");
    var copyBtn = box.querySelector("#gb-snap-copy");
    var dlBtn = box.querySelector("#gb-snap-download");
    var img = box.querySelector("#gb-snap-preview");

    var status = box.querySelector("#gb-snap-status");
    if (!capture || !copyBtn || !dlBtn || !img || !status) return;
    box.dataset.snapInit = "1";
    img.alt = t("snapshot-preview", "Screenshot preview");

    function report(message) {
      status.textContent = message;
      status.hidden = !message;
    }

    function enable(has) {
      copyBtn.disabled = !has;
      dlBtn.disabled = !has;
      img.hidden = !has;
    }
    function toast(msg, type) {
      report(msg);
      var kind = type || "info";
      if (window.GBToasts && window.GBToasts.show) {
        window.GBToasts.show("Snapshot", msg, kind);
      } else {
        console[kind === "error" ? "error" : "log"]("Snapshot:", msg);
      }
    }

    if (!navigator.mediaDevices || typeof navigator.mediaDevices.getDisplayMedia !== "function") {
      capture.disabled = true;
      report(t("snapshot-unavailable", "Screen capture is unavailable in this browser."));
      return;
    }

    capture.addEventListener("click", async function () {
      if (capture.disabled) return;
      var mediaStream = null;
      capture.disabled = true;
      copyBtn.disabled = true;
      dlBtn.disabled = true;
      report(t("label-processing", "Processing…"));
      try {
        mediaStream = await navigator.mediaDevices.getDisplayMedia({ video: true });
        if (!box.isConnected) return;
        var video = document.createElement("video");
        video.srcObject = mediaStream;
        video.muted = true;
        await video.play();
        if (!video.videoWidth || !video.videoHeight) throw new Error("Empty frame");
        var canvas = document.createElement("canvas");
        canvas.width = video.videoWidth;
        canvas.height = video.videoHeight;
        var ctx = canvas.getContext("2d");
        if (!ctx) throw new Error("Canvas context unavailable");
        ctx.drawImage(video, 0, 0);
        var frame = canvas.toDataURL("image/png");
        if (!frame.startsWith("data:image/png")) throw new Error("Empty image");
        dataUrl = frame;
        img.src = dataUrl;
        report(t("snapshot-ready", "Image ready to copy or download."));
      } catch (e) {
        if (e && (e.name === "NotAllowedError" || e.name === "AbortError")) {
          report(t("status-cancelled", "Cancelled"));
        } else {
          toast(t("snapshot-failed", "Could not capture the screen. Try again."), "error");
          console.error("Snapshot capture failed:", e);
        }
      } finally {
        if (mediaStream) {
          try { mediaStream.getTracks().forEach(function (t) { t.stop(); }); } catch (_) { window.gbLogError ? gbLogError(_, "onerror") : console.error("onerror", _); }
        }
        capture.disabled = false;
        enable(!!dataUrl);
      }
    });

    copyBtn.addEventListener("click", async function () {
      if (!dataUrl) return;
      try {
        var blob = await (await fetch(dataUrl)).blob();
        await navigator.clipboard.write([new ClipboardItem({ "image/png": blob })]);
        toast((typeof window.gbT === "function" ? window.gbT("snapshot-copied", "Copied to clipboard") : "Copied to clipboard"), "success");
      } catch (e) {
        toast((typeof window.gbT === "function" ? window.gbT("snapshot-copy-failed", "Copy failed: clipboard or permissions not available") : "Copy failed: clipboard or permissions not available"), "error");
        console.error("Snapshot copy failed:", e);
      }
    });

    dlBtn.addEventListener("click", function () {
      if (!dataUrl) return;
      try {
        var a = document.createElement("a");
        a.href = dataUrl;
        a.download = "snapshot-" + Date.now() + ".png";
        a.click();
      } catch (e) {
        toast((typeof window.gbT === "function" ? window.gbT("app-kit-download-failed", "Download failed") : "Download failed"), "error");
        console.error("Snapshot download failed:", e);
      }
    });
  }

  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", boot, { once: true });
  else boot();
})();
