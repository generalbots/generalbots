"use strict";

// Camera feed preview, alert review actions and recordings/clips lists for
// Video AI (#4787). Pure render helpers keep video.js as the app orchestrator.
(function videoExtrasInit() {
  function eventLabel(type, t) {
    const key = "video-event-" + String(type || "motion").toLowerCase();
    const labels = {
      person: "Person",
      vehicle: "Vehicle",
      motion: "Motion",
      object: "Object",
      face: "Face",
    };
    const fallback = labels[String(type || "").toLowerCase()] || "Detection";
    return t(key, fallback);
  }

  function formatTimeOf(value, ctx) {
    if (typeof ctx.formatTime === "function") return ctx.formatTime(value);
    return value || "-";
  }

  function renderFeed(feed, camera, ctx) {
    const t = ctx.t;
    const escapeHtml = ctx.escapeHtml;
    if (!feed) {
      return '<div class="video-feed-placeholder">' + escapeHtml(t("video-feed-loading", "Loading camera feed…")) + "</div>";
    }
    const kind = ["live", "stale", "offline"].includes(feed.state) ? feed.state : "offline";
    const stateKey = "video-feed-state-" + kind;
    const stateFallback = { live: "Live", stale: "Stale", offline: "Offline" }[kind];
    const stateLabel = escapeHtml(t(stateKey, stateFallback));
    const cameraName = escapeHtml((camera && (camera.name || camera.nome)) || feed.name || t("video-camera", "Camera"));
    const location = escapeHtml((camera && (camera.location || camera.localizacao)) || "");
    let body;
    if (feed.playable_url) {
      const src = escapeHtml(feed.playable_url);
      body = '<video class="video-feed-video" controls muted playsinline preload="metadata" src="' + src +
        '" aria-label="' + cameraName + '"></video>';
    } else {
      const reasonKey = kind === "offline" ? "video-feed-reason-offline"
        : kind === "stale" ? "video-feed-reason-stale"
        : "video-feed-reason-rtsp";
      const reasonFallback = {
        "video-feed-reason-offline": "This camera is offline. No live stream is available.",
        "video-feed-reason-stale": "The last frame is stale. Waiting for a fresh camera frame.",
        "video-feed-reason-rtsp": "Browser playback is unavailable for this RTSP stream.",
      }[reasonKey];
      body = '<div class="video-feed-placeholder"><strong>' + cameraName + "</strong><span>" +
        escapeHtml(t(reasonKey, reasonFallback)) + "</span></div>";
    }
    const lastSeen = feed.last_seen ? escapeHtml(formatTimeOf(feed.last_seen, ctx)) : "";
    const meta = '<div class="video-feed-meta"><span class="camera-state-badge ' + kind + '">' + stateLabel +
      "</span>" + (location ? '<span class="video-feed-location">' + location + "</span>" : "") +
      (lastSeen ? '<span class="video-feed-seen">' + escapeHtml(t("video-last-confirmed", "Last confirmed")) + ": " + lastSeen + "</span>" : "") +
      "</div>";
    return '<div class="video-feed-frame">' + body + "</div>" + meta;
  }

  function alertActionHtml(alert, ctx) {
    if (!alert || !alert.id) return "";
    const t = ctx.t;
    const escapeHtml = ctx.escapeHtml;
    const acknowledged = Boolean(alert.acknowledged);
    const stateLabel = acknowledged
      ? t("video-alert-acknowledged", "Acknowledged")
      : t("video-alert-open", "Open");
    const actionLabel = acknowledged
      ? t("video-alert-reopen", "Reopen")
      : t("video-alert-acknowledge", "Acknowledge");
    const next = acknowledged ? "false" : "true";
    return '<div class="alert-actions">' +
      '<span class="alert-state' + (acknowledged ? " acknowledged" : "") + '">' + escapeHtml(stateLabel) + "</span>" +
      '<button type="button" class="btn btn-sm alert-ack-btn" data-alert-id="' + escapeHtml(alert.id) +
      '" data-next-ack="' + next + '">' + escapeHtml(actionLabel) + "</button></div>";
  }

  function renderRecordings(payload, ctx) {
    const t = ctx.t;
    const escapeHtml = ctx.escapeHtml;
    const recordings = (payload && (payload.recordings || payload.items)) || [];
    const clips = (payload && payload.clips) || [];
    if (!recordings.length && !clips.length) {
      return '<div class="loading">' + escapeHtml(t("video-no-recordings", "No recordings or clips recorded")) + "</div>";
    }
    const parts = [];
    if (recordings.length) {
      parts.push('<h4 class="recordings-group-title">' + escapeHtml(t("video-recordings", "Recordings")) + "</h4>");
      parts.push(recordings.map((item) => {
        const title = escapeHtml(eventLabel(item.event_type || item.title, t));
        const camera = escapeHtml(item.camera_name || t("video-camera", "Camera"));
        const time = escapeHtml(formatTimeOf(item.captured_at, ctx));
        const size = item.file_size != null
          ? escapeHtml(t("video-file-size", "{size} bytes", { size: item.file_size }))
          : "";
        return '<article class="recording-item" data-recording-id="' + escapeHtml(item.id) + '">' +
          '<div class="recording-main"><strong>' + title + "</strong>" +
          '<span class="recording-camera">' + camera + "</span></div>" +
          '<div class="recording-meta"><span>' + time + "</span>" +
          (size ? "<span>" + size + "</span>" : "") + "</div></article>";
      }).join(""));
    }
    if (clips.length) {
      parts.push('<h4 class="recordings-group-title">' + escapeHtml(t("video-clips", "Clips")) + "</h4>");
      parts.push(clips.map((item) => {
        const name = escapeHtml(item.name || t("video-clip", "Clip"));
        const format = escapeHtml(String(item.format || "").toUpperCase());
        const created = escapeHtml(formatTimeOf(item.created_at, ctx));
        const link = item.available && item.download_url
          ? '<a class="btn btn-sm" href="' + escapeHtml(item.download_url) + '" download>' +
            escapeHtml(t("video-download-clip", "Download clip")) + "</a>"
          : '<span class="recording-stored">' + escapeHtml(t("video-clip-stored", "Stored in Drive")) + "</span>";
        const status = escapeHtml(t("video-clip-" + String(item.status || "ready").toLowerCase(), item.status || "ready"));
        return '<article class="recording-item clip-item" data-clip-id="' + escapeHtml(item.id) + '">' +
          '<div class="recording-main"><strong>' + name + "</strong>" +
          '<span class="recording-camera">' + format + " · " + status + "</span></div>" +
          '<div class="recording-meta"><span>' + created + "</span>" + link + "</div></article>";
      }).join(""));
    }
    return parts.join("");
  }

  function bind(ctx) {
    const state = ctx.state;
    const apiBase = ctx.apiBase;

    function renderFeed() {
      const section = ctx.getElementById("videoFeed");
      const body = ctx.getElementById("videoFeedBody");
      const status = ctx.getElementById("videoFeedStatus");
      if (!section || !body) return;
      if (!state.selectedCamera) {
        section.hidden = true;
        return;
      }
      const camera = (state.cameras || []).find((item) => String(item.id) === String(state.selectedCamera));
      section.hidden = false;
      body.innerHTML = renderFeedMarkup(state.feed, camera, ctx);
      if (status) {
        status.textContent = (camera && (camera.name || camera.nome)) || ctx.t("video-camera", "Camera");
      }
    }

    async function loadFeed(cameraId) {
      if (!cameraId) return;
      state.feed = null;
      renderFeed();
      try {
        const resp = await fetch(`${apiBase}/cameras/${encodeURIComponent(cameraId)}/stream`);
        if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
        if (String(state.selectedCamera) !== String(cameraId)) return;
        state.feed = await resp.json();
      } catch (err) {
        console.error("Failed to load camera feed:", err);
        if (String(state.selectedCamera) === String(cameraId)) state.feed = { state: "offline", reason_code: "offline" };
      }
      renderFeed();
    }

    function renderRecordings(payload) {
      const list = ctx.getElementById("videoRecordingsList");
      const status = ctx.getElementById("videoRecordingsStatus");
      if (!list) return;
      state.recordings = payload || { recordings: [], clips: [] };
      list.innerHTML = renderRecordingsMarkup(state.recordings, ctx);
      if (status) status.textContent = "";
    }

    async function loadRecordings() {
      const status = ctx.getElementById("videoRecordingsStatus");
      try {
        const resp = await fetch(`${apiBase}/recordings`);
        if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
        const data = await resp.json();
        renderRecordings(data);
      } catch (err) {
        console.error("Failed to load recordings:", err);
        renderRecordings({ recordings: [], clips: [] });
        if (status) {
          status.textContent = err.message === "HTTP 401" || err.message === "HTTP 403"
            ? ctx.t("video-permission-denied", "You do not have permission to view recordings.")
            : ctx.t("video-recordings-error", "Could not load recordings and clips.");
        }
      }
    }

    async function updateAlert(alertId, acknowledged) {
      try {
        const resp = await fetch(`${apiBase}/alerts/${encodeURIComponent(alertId)}`, {
          method: "PUT",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ acknowledged }),
        });
        if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
        await ctx.loadAlerts();
        await ctx.loadAnalytics();
        ctx.showToast(ctx.t("video-alert-updated", "Alert updated"));
      } catch (err) {
        ctx.showToast(`${ctx.t("video-alert-update-failed", "Failed to update alert")}: ${err.message}`, "error");
      }
    }

    return { renderFeed, loadFeed, renderRecordings, loadRecordings, updateAlert };
  }

  function renderFeedMarkup(feed, camera, ctx) {
    return renderFeed(feed, camera, ctx);
  }

  function renderRecordingsMarkup(payload, ctx) {
    return renderRecordings(payload, ctx);
  }

  window.GBVideoExtras = {
    eventLabel,
    renderFeed,
    alertActionHtml,
    renderRecordings,
    bind,
  };
})();
