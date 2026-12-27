# Video AI 🟡 PREVIEW - AI Monitoring

> **AI-powered camera monitoring**

<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/video-screen.svg" alt="Video Interface Screen" width="960" height="600"></div></figure>

---

## Overview

Video is an AI-powered camera monitoring system within General Bots Suite. Monitor live camera feeds, detect objects, people, and vehicles in real-time, receive intelligent alerts, and analyze video analytics. Cameras are added by RTSP URL; the detection calls are proxied to the media service, so the quality of detection depends on the model behind it rather than on the camera hardware.

### Camera feeds, alerts and recordings

- **Feeds** — Selecting a camera opens the Camera feed panel. The API reports the honest state (`live`, `stale` or `offline`) from the camera's last confirmed frame. Browsers cannot play RTSP directly, so an RTSP camera shows an explicit "browser playback unavailable" state instead of a fake live video; only a browser-playable HTTP(S) URL without embedded credentials is exposed as a video element.
- **Alerts** — Detection events appear in Recent alerts with camera, event type, severity, description and open/acknowledged state. Acknowledge or reopen writes `acknowledged_at` through `PUT /api/video/alerts/:id`, and the change is shown again after reload.
- **Recordings and clips** — The Recordings and clips panel lists camera snapshots from `monitoring_snapshots` and completed exports from `video_exports`. A clip download link is shown only when the rendered local file exists; otherwise the item is marked as stored in Drive.
- **Analytics** — The summary includes detections today, uptime, storage used, cameras online, open alerts and total recordings.

---

## Features

### Cameras

| Action | Description |
|--------|-------------|
| **Add Camera** | Connect RTSP, ONVIF, or IP cameras |
| **View Feeds** | Real-time video streaming with low latency |
| **Configure** | Set resolution, frame rate, and recording quality |
| **Group** | Organize cameras by location or function |
| **Health Check** | Monitor camera status and connectivity |

### Detection

| Type | Description |
|------|-------------|
| **People** | Person detection with bounding boxes |
| **Vehicles** | Car, truck, motorcycle, bicycle recognition |
| **Objects** | Custom object detection training |
| **Faces** | Face detection and recognition |
| **Motion** | Motion detection with sensitivity settings |

### Alerts

| Feature | Description |
|---------|-------------|
| **Notifications** | Email, SMS, push, and webhook alerts |
| **Rules** | Create custom detection rules |
| **Schedules** | Set alert active hours |
| **Cooldowns** | Prevent alert flooding |
| **Escalation** | Multi-level alert escalation |

### Analytics

| Metric | Description |
|--------|-------------|
| **Counts** | People/vehicle counts per time period |
| **Trends** | Historical analysis and patterns |
| **Heatmaps** | Activity visualization |
| **Dwell Time** | Time spent in specific areas |
| **Occupancy** | Real-time occupancy tracking |

### Recording

| Feature | Description |
|---------|-------------|
| **Continuous** | 24/7 recording to storage |
| **Event-Based** | Record on detection events |
| **Playback** | Timeline-based video review |
| **Export** | Download clips as MP4 |
| **Retention** | Configurable storage policies |

---

## Keyboard Shortcuts

| Shortcut | Action |
|----------|--------|
| `G` then `C` | Go to Cameras |
| `G` then `D` | Go to Detections |
| `G` then `A` | Go to Alerts |
| `Space` | Play/Pause feed |
| `F` | Toggle fullscreen |
| `N` | Next camera |
| `P` | Previous camera |
| `R` | Start recording |
| `/` | Focus search |

---

## Video via Chat

### Viewing Camera Feeds

<div class="wa-chat">
  <div class="wa-message user">
    <div class="wa-bubble">
      <p>Show camera feeds</p>
      <div class="wa-time">10:00</div>
    </div>
  </div>
  <div class="wa-message bot">
    <div class="wa-bubble">
      <p>📹 Camera Feeds Status:</p>
      <p>✅ Front Door - Online (1080p)</p>
      <p>✅ Parking Lot - Online (720p)</p>
      <p>✅ Lobby - Online (1080p)</p>
      <p>⚠️ Warehouse - Offline</p>
      <p>📊 3/4 cameras active</p>
      <div class="wa-time">10:00</div>
    </div>
  </div>
</div>

### Checking Alerts

<div class="wa-chat">
  <div class="wa-message user">
    <div class="wa-bubble">
      <p>Any alerts today?</p>
      <div class="wa-time">10:05</div>
    </div>
  </div>
  <div class="wa-message bot">
    <div class="wa-bubble">
      <p>🔔 Today's Alerts (5 total):</p>
      <p>08:15 - Person detected at Front Door</p>
      <p>09:30 - Vehicle in restricted area</p>
      <p>09:45 - Motion detected after hours</p>
      <p>10:00 - Unrecognized face at Lobby</p>
      <p>10:02 - Crowd detected in Parking Lot</p>
      <div class="wa-time">10:05</div>
    </div>
  </div>
</div>

---

## API Reference

| Endpoint | Method | Description |
|----------|--------|-------------|
| `/api/video/cameras` | GET | List all cameras |
| `/api/video/cameras` | POST | Add a camera (RTSP/RTSPS URL validation) |
| `/api/video/cameras/:id/stream` | GET | Read camera feed state and browser playback availability |
| `/api/video/detections` | GET | Query detection events (alias of alerts list) |
| `/api/video/alerts` | GET | List alerts |
| `/api/video/alerts/:id` | PUT | Acknowledge or reopen an alert |
| `/api/video/analytics` | GET | Get the monitoring analytics summary |
| `/api/video/analytics/counts` | GET | Alias of the analytics summary |
| `/api/video/recordings` | GET | List camera snapshots and exported clips |

---

## Sample data

`botvideo::fixture` provides deterministic, idempotent sample data scoped to a
sample tenant/branch/bot/user (all ids are UUIDv5 values derived from the
branch and fixture key, matching the `gb-sample` namespace):

- three cameras (two online, one offline), four detection events (two open,
  two acknowledged), three snapshots, one sample project, two clips, one
  completed export and its analytics row;
- Drive snapshot images and small MP4 clip objects under `video/` written by
  `seed_drive_objects` with idempotent object-exists checks;
- no live stream, no real camera endpoint, no credentials, PII, outbound
  effects or paid model calls.

The fixture functions are `botvideo::fixture::seed_sample` (database rows,
returning the seeded table/id list for the branch ledger) and
`botvideo::fixture_drive::seed_drive_objects` (Drive objects). The server
sample-data bootstrap calls them for the sample tenant and branch sample pack.

---

## Related Pages

- [Dashboards](dashboards.md) — Real-time monitoring dashboards
- [Analytics](analytics.md) — Advanced analytics and reporting
- [Tasks](tasks.md) — Surveillance task management
- [Meet](meet.md) — Live video conferencing