if (window.GBAppLifecycle) GBAppLifecycle.begin("video");
(function() {
'use strict';
const API_BASE = '/api/video';
const state = { cameras: [], alerts: [], analytics: {}, selectedCamera: null, selectedTime: null, live: true, token: 0 };

document.querySelectorAll('[data-close]').forEach(btn => {
  btn.addEventListener('click', () => {
    document.getElementById(btn.dataset.close).classList.remove('active');
  });
});

document.querySelectorAll('.modal-overlay').forEach(overlay => {
  overlay.addEventListener('click', (e) => {
    if (e.target === overlay) overlay.classList.remove('active');
  });
});

function showToast(message, type = 'success') {
  const toast = document.getElementById('toast');
  if (!toast) return;
  toast.textContent = message;
  toast.className = `toast ${type} show`;
  setTimeout(() => toast.classList.remove('show'), 3000);
}

function t(key, fallback) {
  return window.gbT ? window.gbT(key, fallback) : fallback;
}

function escapeHtml(str) {
  if (str == null) return '';
  return String(str)
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;')
    .replace(/'/g, '&#39;');
}

function formatTime(dateStr) {
  if (!dateStr) return '-';
  const d = new Date(dateStr);
  const now = new Date();
  const diffMs = now - d;
  const diffMin = Math.floor(diffMs / 60000);
  if (diffMin < 1) return t('video-now', 'now');
  if (diffMin < 60) return `${diffMin} ${t('video-min-ago', 'min ago')}`;
  const diffH = Math.floor(diffMin / 60);
  if (diffH < 24) return `${diffH} ${t('video-hour-ago', 'h ago')}`;
  return gbFormatDate(d);
}

// #3519 — a camera is only live when the last confirmed frame is recent. A
// frozen browser frame must never be presented as live footage.
function cameraState(cam) {
  const status = String(cam.status || '').toLowerCase();
  const lastSeen = cam.last_seen || cam.last_frame_at || cam.last_confirmed_at || cam.updated_at;
  const ageMs = lastSeen ? Date.now() - new Date(lastSeen).getTime() : null;
  const hasFreshFrame = ageMs != null && Number.isFinite(ageMs) && ageMs < 90000;
  const hasRecording = cam.recording === true || cam.has_recording === true || cam.mode === 'recorded';
  if (status === 'online' && hasFreshFrame) return 'live';
  if (status === 'online' || (hasRecording && status !== 'offline')) return status === 'online' ? 'stale' : 'recorded';
  if (hasRecording) return 'recorded';
  return 'offline';
}

function cameraStateLabel(kind) {
  return t('video-state-' + kind, {
    live: 'Live', recorded: 'Recorded', offline: 'Offline', stale: 'Stale'
  }[kind] || kind);
}

function lastConfirmed(cam) {
  const lastSeen = cam.last_seen || cam.last_frame_at || cam.last_confirmed_at || cam.updated_at;
  if (!lastSeen) return t('video-no-confirmed-frame', 'No confirmed frame');
  const date = new Date(lastSeen);
  return t('video-last-confirmed', 'Last confirmed') + ': ' + (isNaN(date.getTime()) ? String(lastSeen) : gbFormatDateTime(date));
}

function renderCameras(cameras) {
  const grid = document.getElementById('camerasGrid');
  if (!grid) return;
  if (!cameras.length) {
    grid.innerHTML = '<div class="loading">' + escapeHtml(t('video-no-cameras', 'No cameras configured')) + '</div>';
    return;
  }
  grid.innerHTML = cameras.map(cam => {
    const kind = cameraState(cam);
    const online = kind === 'live';
    const name = escapeHtml(cam.name || cam.nome || t('video-no-name', 'No name'));
    const loc = escapeHtml(cam.location || cam.localizacao || '');
    const lastAlert = escapeHtml(cam.last_alert || cam.ultimo_alerta || '');
    const cameraId = escapeHtml(cam.id != null ? String(cam.id) : '');
    return `
    <div class="camera-card camera-${kind}" data-id="${cameraId}" data-state="${kind}" tabindex="0" role="button" aria-label="${name}">
      <div class="camera-preview">
        <span class="camera-state-badge ${kind}">${escapeHtml(cameraStateLabel(kind))}</span>
        <span>${kind === 'live' ? escapeHtml(t('video-live', 'Live feed')) : escapeHtml(cameraStateLabel(kind))}</span>
      </div>
      <div class="camera-info">
        <span class="camera-name">${name}</span>
        <span class="camera-status">
          <span class="status-dot ${online ? 'online' : 'offline'}"></span>
          ${escapeHtml(cameraStateLabel(kind))}
        </span>
        <span class="camera-confirmed">${escapeHtml(lastConfirmed(cam))}</span>
      </div>
      ${loc ? `<div class="camera-location">📍 ${loc}</div>` : ''}
      ${lastAlert ? `<div class="camera-last-alert">⚠️ ${lastAlert}</div>` : ''}
    </div>
  `;
  }).join('');
}

function renderAlerts(alerts) {
  const list = document.getElementById('alertsList');
  if (!list) return;
  if (!alerts.length) {
    list.innerHTML = '<div class="loading">' + escapeHtml(t('video-no-alerts', 'No alerts recorded')) + '</div>';
    return;
  }
  list.innerHTML = alerts.map(a => {
    const sev = String(a.severity || a.severidade || 'medium').toLowerCase();
    const sevSafe = ['low', 'medium', 'high', 'critical'].includes(sev) ? sev : 'medium';
    const cameraId = a.camera_id || a.cameraId || '';
    return `
    <div class="alert-item" data-camera-id="${escapeHtml(cameraId)}" data-time="${escapeHtml(a.timestamp || '')}">
      <div class="alert-time">${escapeHtml(formatTime(a.timestamp))}</div>
      <div class="alert-content">
        <div class="alert-camera">${escapeHtml(a.camera || a.camera_name || t('video-camera', 'Camera'))}</div>
        <div class="alert-type">${escapeHtml(a.type || a.tipo || t('video-motion-detected', 'Motion detected'))}</div>
        <span class="severity-badge ${sevSafe}">${escapeHtml(sevSafe.toUpperCase())}</span>
      </div>
    </div>
  `;
  }).join('');
}

function timelineAlerts(cameraId) {
  return state.alerts.filter((alert) => {
    const id = alert.camera_id || alert.cameraId;
    return cameraId && id && String(id) === String(cameraId);
  }).sort((left, right) => new Date(left.timestamp) - new Date(right.timestamp));
}

function renderTimeline() {
  const section = document.getElementById('videoTimeline');
  const track = document.getElementById('videoTimelineTrack');
  const status = document.getElementById('videoTimelineStatus');
  const label = document.getElementById('videoTimelineCamera');
  if (!section || !track) return;
  if (!state.selectedCamera) {
    section.hidden = true;
    return;
  }
  const camera = state.cameras.find((item) => String(item.id) === String(state.selectedCamera));
  section.hidden = false;
  label.textContent = (camera && (camera.name || camera.nome)) || t('video-camera', 'Camera');
  const alerts = timelineAlerts(state.selectedCamera);
  const kind = camera ? cameraState(camera) : 'offline';
  if (window.__videoAssistant) {
    window.__videoAssistant.setContext(((camera && (camera.name || camera.nome)) || t('video-camera', 'Camera')) + ' · ' + cameraStateLabel(kind));
  }
  if (!alerts.length) {
    track.innerHTML = '<div class="video-timeline-empty">' +
      escapeHtml(t('video-timeline-no-events', 'No events recorded for this camera.')) + '</div>';
    status.textContent = t('video-playback-unavailable', 'Recorded playback is unavailable for this time.');
    return;
  }
  const start = new Date(alerts[0].timestamp).getTime();
  const end = new Date(alerts[alerts.length - 1].timestamp).getTime();
  const span = Math.max(1, end - start);
  track.innerHTML = alerts.map((alert) => {
    const at = new Date(alert.timestamp).getTime();
    const left = span ? Math.round(((at - start) / span) * 100) : 0;
    return '<button type="button" class="video-timeline-event" style="left:' + left + '%" ' +
      'data-timestamp="' + escapeHtml(alert.timestamp) + '" ' +
      'title="' + escapeHtml(formatTime(alert.timestamp)) + '">' +
      '<span class="video-timeline-dot"></span></button>';
  }).join('');
  if (state.selectedTime) {
    const selected = new Date(state.selectedTime).getTime();
    const nearest = alerts.some((alert) => Math.abs(new Date(alert.timestamp).getTime() - selected) < 30000);
    status.textContent = nearest
      ? t('video-timeline-selected', 'Selected event at {time}', { time: formatTime(state.selectedTime) })
      : t('video-playback-unavailable', 'Recorded playback is unavailable for this time.');
  } else {
    status.textContent = kind === 'live'
      ? t('video-timeline-live', 'Showing the live edge. Choose an event to review the recording.')
      : t('video-timeline-recorded', 'Showing recorded events for this camera.');
  }
}

function renderAnalytics(analytics) {
  const list = document.getElementById('analyticsList');
  if (!list) return;
  const num = (value) => {
    const n = Number(value);
    return Number.isFinite(n) ? n : 0;
  };
  const items = [
    { label: t('video-detections-today', 'Detections today'), value: num(analytics.detections_today || analytics.detecoes_hoje) },
    { label: t('video-uptime', 'Uptime'), value: `${num(analytics.uptime)}%` },
    { label: t('video-storage', 'Storage'), value: `${num(analytics.storage_used || analytics.armazenamento)} GB` },
    { label: t('video-cameras-online', 'Cameras online'), value: `${num(analytics.cameras_online)} / ${num(analytics.cameras_total)}` }
  ];
  list.innerHTML = items.map(i => `
    <div class="analytics-item">
      <span class="analytics-label">${escapeHtml(i.label)}</span>
      <span class="analytics-value">${escapeHtml(i.value)}</span>
    </div>
  `).join('');

  const statDetections = document.getElementById('statDetections');
  const statUptime = document.getElementById('statUptime');
  const statStorage = document.getElementById('statStorage');
  const statCamerasActive = document.getElementById('statCamerasActive');
  if (statDetections) statDetections.textContent = num(analytics.detections_today || analytics.detecoes_hoje);
  if (statUptime) statUptime.textContent = `${num(analytics.uptime)}%`;
  if (statStorage) statStorage.textContent = `${num(analytics.storage_used || analytics.armazenamento)} GB`;
  if (statCamerasActive) statCamerasActive.textContent = num(analytics.cameras_online);
}

async function loadCameras() {
  try {
    const resp = await fetch(`${API_BASE}/cameras`);
    if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
    const data = await resp.json();
    state.cameras = Array.isArray(data) ? data : (data.cameras || data.items || data.data || []);
    renderCameras(state.cameras);
    if (state.selectedCamera) renderTimeline();
  } catch (err) {
    console.error('Erro ao carregar câmeras:', err);
    renderCameras([]);
  }
}

async function loadAlerts() {
  try {
    const resp = await fetch(`${API_BASE}/alerts`);
    if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
    const data = await resp.json();
    state.alerts = Array.isArray(data) ? data : (data.items || data.data || []);
    renderAlerts(state.alerts);
    if (state.selectedCamera) renderTimeline();
  } catch (err) {
    console.error('Failed to load alerts:', err);
    renderAlerts([]);
  }
}

async function loadAnalytics() {
  try {
    const resp = await fetch(`${API_BASE}/analytics`);
    if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
    const data = await resp.json();
    state.analytics = data;
    renderAnalytics(data);
  } catch (err) {
    console.error('Erro ao carregar analytics:', err);
    renderAnalytics({});
  }
}

async function loadAll() {
  await Promise.all([loadCameras(), loadAlerts(), loadAnalytics()]);
}

async function addCamera() {
  const payload = {
    name: (document.getElementById('cameraName').value || '').trim(),
    stream_url: (document.getElementById('cameraRtsp').value || '').trim(),
    location: (document.getElementById('cameraLocation').value || '').trim()
  };

  if (!payload.name) {
    showToast(t('video-name-required', 'Name is required'), 'error');
    return;
  }
  if (!payload.stream_url) {
    showToast(t('video-rtsp-required', 'RTSP URL is required'), 'error');
    return;
  }
  let parsedUrl = null;
  try {
    parsedUrl = new URL(payload.stream_url);
  } catch (err) {
    showToast(t('video-rtsp-invalid', 'RTSP URL must look like rtsp://host/stream'), 'error');
    return;
  }
  if (!['rtsp:', 'rtsps:'].includes(parsedUrl.protocol)) {
    showToast(t('video-rtsp-scheme', 'RTSP URL must use rtsp:// or rtsps://'), 'error');
    return;
  }
  if (!parsedUrl.hostname) {
    showToast(t('video-rtsp-host', 'RTSP URL must include a host'), 'error');
    return;
  }

  try {
    const resp = await fetch(`${API_BASE}/cameras`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(payload)
    });
    if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
    showToast(t('video-camera-added', 'Camera added'));
    document.getElementById('addCameraModal').classList.remove('active');
    document.getElementById('cameraName').value = '';
    document.getElementById('cameraRtsp').value = '';
    document.getElementById('cameraLocation').value = '';
    loadCameras();
  } catch (err) {
    showToast(`${t('video-add-failed', 'Failed to add camera')}: ${err.message}`, 'error');
  }
}

const btnAddCamera = document.getElementById('btnAddCamera');
const btnSaveCamera = document.getElementById('btnSaveCamera');
const btnRefreshCameras = document.getElementById('btnRefreshCameras');
const btnRefreshAlerts = document.getElementById('btnRefreshAlerts');
if (btnAddCamera) btnAddCamera.addEventListener('click', () => {
  const modal = document.getElementById('addCameraModal');
  modal.classList.add('active');
  const firstField = document.getElementById('cameraName');
  if (firstField) firstField.focus();
});
document.addEventListener('keydown', (e) => {
  if (e.key !== 'Escape') return;
  const modal = document.getElementById('addCameraModal');
  if (modal && modal.classList.contains('active')) {
    modal.classList.remove('active');
    if (btnAddCamera) btnAddCamera.focus();
  }
});
if (btnSaveCamera) btnSaveCamera.addEventListener('click', addCamera);
if (btnRefreshCameras) btnRefreshCameras.addEventListener('click', loadCameras);
if (btnRefreshAlerts) btnRefreshAlerts.addEventListener('click', loadAlerts);

const camerasGrid = document.getElementById('camerasGrid');
if (camerasGrid) {
  const selectFromCard = (card) => {
    if (!card || !card.dataset.id) return;
    state.token += 1;
    state.selectedCamera = card.dataset.id;
    state.selectedTime = null;
    state.live = false;
    renderCameras(state.cameras);
    renderTimeline();
  };
  camerasGrid.addEventListener('click', (event) => selectFromCard(event.target.closest('.camera-card')));
  camerasGrid.addEventListener('keydown', (event) => {
    if (event.key !== 'Enter' && event.key !== ' ') return;
    const card = event.target.closest('.camera-card');
    if (card) { event.preventDefault(); selectFromCard(card); }
  });
}

const alertsList = document.getElementById('alertsList');
if (alertsList) {
  alertsList.addEventListener('click', (event) => {
    const item = event.target.closest('.alert-item');
    if (!item) return;
    const cameraId = item.dataset.cameraId;
    if (cameraId) state.selectedCamera = cameraId;
    state.selectedTime = item.dataset.time || null;
    state.live = false;
    state.token += 1;
    renderCameras(state.cameras);
    renderTimeline();
  });
}

const timelineTrack = document.getElementById('videoTimelineTrack');
if (timelineTrack) {
  timelineTrack.addEventListener('click', (event) => {
    const marker = event.target.closest('.video-timeline-event');
    if (!marker) return;
    state.selectedTime = marker.dataset.timestamp || null;
    state.live = false;
    renderTimeline();
  });
}

const returnLive = document.getElementById('videoReturnLive');
if (returnLive) {
  returnLive.addEventListener('click', () => {
    state.token += 1;
    state.live = true;
    state.selectedTime = null;
    state.selectedCamera = null;
    renderTimeline();
    renderCameras(state.cameras);
  });
}

window.addEventListener('resize', () => {
  if (state.selectedCamera) renderTimeline();
});

document.addEventListener('gb-window-close', (event) => {
  if (!event || !event.detail || event.detail.id !== 'video') return;
  document.querySelectorAll('#videoApp video, #videoApp audio').forEach((media) => {
    media.pause();
    media.removeAttribute('src');
    media.load();
  });
  state.token += 1;
});

loadAll();
if (window.__videoPollTimer) clearInterval(window.__videoPollTimer);
window.__videoPollTimer = window.GBAppLifecycle
  ? GBAppLifecycle.interval("video", loadAlerts, 30000)
  : setInterval(loadAlerts, 30000);

const videoAssistantHost = document.getElementById('videoAssistant');
if (window.GBEntityChat && videoAssistantHost) {
  window.__videoAssistant = window.GBEntityChat.mount(videoAssistantHost, {
    entity: 'video',
    label: t('video-connection-state', 'Connection state'),
    context: t('video-state-live', 'Live'),
    question: t('video-assistant-question', 'Explain the playback controls and connection state')
  });
}
})();
