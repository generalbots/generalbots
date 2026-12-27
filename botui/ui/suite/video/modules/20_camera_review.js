"use strict";

// #3519 — pure camera and event-review rules shared by the Video AI app and
// its offline self-test. A camera is live only when its last confirmed frame
// is recent; recorded review must never borrow the live state. The alert API
// identifies a camera by name, so an alert is matched by id when present and
// by name otherwise.
(function reviewInit() {
  const FRESH_FRAME_MS = 90000;
  const EVENT_TOLERANCE_MS = 30000;

  function t(key, fallback) {
    return window.gbT ? window.gbT(key, fallback) : fallback;
  }

  function lastFrameAt(cam) {
    return cam && (cam.last_seen || cam.last_frame_at || cam.last_confirmed_at || cam.updated_at);
  }

  function hasFreshFrame(cam) {
    const lastSeen = lastFrameAt(cam);
    const at = lastSeen ? new Date(lastSeen).getTime() : NaN;
    if (!Number.isFinite(at) || !Number.isFinite(Date.now())) return false;
    const age = Date.now() - at;
    return age >= 0 && age < FRESH_FRAME_MS;
  }

  function hasRecordingFlag(cam) {
    return cam.recording === true || cam.has_recording === true || cam.mode === 'recorded';
  }

  function cameraState(cam, hasEvents) {
    const status = String((cam && cam.status) || '').toLowerCase();
    const recording = hasRecordingFlag(cam || {}) || hasEvents === true;
    // An offline camera can still have recorded events to review, but a fresh
    // timestamp never turns an offline camera back into live footage.
    if (status !== 'offline' && hasFreshFrame(cam)) return 'live';
    if (status === 'online') return 'stale';
    return recording ? 'recorded' : 'offline';
  }

  function stateLabel(kind) {
    return t('video-state-' + kind, {
      live: 'Live', recorded: 'Recorded', offline: 'Offline', stale: 'Stale'
    }[kind] || kind);
  }

  function sameCamera(alert, camera) {
    if (!alert || !camera) return false;
    const alertId = alert.camera_id || alert.cameraId;
    const cameraId = camera.id != null ? String(camera.id) : '';
    if (alertId != null && alertId !== '' && cameraId) return String(alertId) === cameraId;
    const alertName = alert.camera_name || alert.camera || '';
    const cameraName = camera.name || camera.nome || '';
    return Boolean(alertName && cameraName && String(alertName) === String(cameraName));
  }

  function timelineAlerts(alerts, camera) {
    return (alerts || [])
      .filter((alert) => sameCamera(alert, camera))
      .sort((left, right) => new Date(left.timestamp) - new Date(right.timestamp));
  }

  function isReviewing(state, cameraId) {
    return Boolean(state && state.live === false && state.selectedTime &&
      state.selectedCamera != null && cameraId != null &&
      String(state.selectedCamera) === String(cameraId));
  }

  function reviewKind(camera, hasEvents, state) {
    if (isReviewing(state, camera && camera.id)) return 'recorded';
    return cameraState(camera, hasEvents);
  }

  function selectedEventIndex(alerts, time) {
    if (!time) return -1;
    const target = new Date(time).getTime();
    if (!Number.isFinite(target)) return -1;
    let best = Infinity;
    let index = -1;
    (alerts || []).forEach((alert, position) => {
      const at = new Date(alert.timestamp).getTime();
      const distance = Number.isFinite(at) ? Math.abs(at - target) : Infinity;
      if (distance < best) { best = distance; index = position; }
    });
    return best <= EVENT_TOLERANCE_MS ? index : -1;
  }

  function cameraIdForAlert(item, cameras) {
    if (!item || !item.dataset) return '';
    const id = item.dataset.cameraId;
    const known = (cameras || []).find((cam) => id && String(cam.id) === String(id));
    if (known) return String(known.id);
    const name = item.dataset.cameraName || '';
    const byName = (cameras || []).find(
      (cam) => String(cam.name || cam.nome || '') === String(name)
    );
    return byName ? String(byName.id) : '';
  }

  function lastConfirmed(cam, formatDateTime) {
    const lastSeen = lastFrameAt(cam);
    if (!lastSeen) return t('video-no-confirmed-frame', 'No confirmed frame');
    const date = new Date(lastSeen);
    const stamp = isNaN(date.getTime())
      ? String(lastSeen)
      : (typeof formatDateTime === 'function' ? formatDateTime(date) : date.toISOString());
    return t('video-last-confirmed', 'Last confirmed') + ': ' + stamp;
  }

  window.GBVideoReview = {
    FRESH_FRAME_MS,
    EVENT_TOLERANCE_MS,
    cameraState,
    stateLabel,
    timelineAlerts,
    isReviewing,
    reviewKind,
    selectedEventIndex,
    cameraIdForAlert,
    lastConfirmed,
  };
})();
