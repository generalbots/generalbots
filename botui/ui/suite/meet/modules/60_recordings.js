/* Meet — meeting recording (capture, upload) and recordings panel.
 * #3049: Record only created a server row; nothing captured audio, Stop marked
 * the row ready over a missing object, and Transcribe was a debug log. The room
 * now records the mixed audio, uploads it after Stop, and transcribes it. */
(function () {
    "use strict";

    var recording = {
        active: false,
        recordingId: null,
        startedAt: null,
        timerInterval: null
    };

    var capture = {
        media: null,
        chunks: [],
        audioContext: null
    };
    function t(key, fallback, params) {
        // #3049 — this local wrapper dropped the params, so a message with a
        // placeholder rendered it literally ("Transcription failed: { $error }").
        return typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
    }
    function accessToken() {
        try {
            if (typeof window.getGBAccessToken === "function") {
                var fromShell = window.getGBAccessToken();
                if (fromShell) return fromShell;
            }
            return (
                window.localStorage.getItem("gb-access-token") ||
                window.sessionStorage.getItem("gb-access-token") ||
                ""
            );
        } catch (e) {
            return "";
        }
    }
    function apiFetch(url, options) {
        options = options || {};
        options.headers = Object.assign({ "Content-Type": "application/json" }, options.headers || {});
        var token = accessToken();
        if (token) {
            options.headers.Authorization = "Bearer " + token;
        }
        return fetch(url, options).then(function (resp) {
            if (!resp.ok) {
                return resp.json().catch(function () { return {}; }).then(function (body) {
                    throw new Error((body && body.error) || ("HTTP " + resp.status));
                });
            }
            return resp.json();
        });
    }
    function roomId() {
        return (window._meetState && window._meetState.roomId) || "";
    }
    function roomPath(suffix) {
        return "/api/meet/rooms/" + encodeURIComponent(roomId()) + suffix;
    }
    function statusOf(item) {
        return String((item && item.status) || "").toLowerCase();
    }
    function formatElapsed(ms) {
        var total = Math.floor(ms / 1000);
        var h = Math.floor(total / 3600);
        var m = Math.floor((total % 3600) / 60);
        var s = total % 60;
        var pad = function (n) { return n < 10 ? "0" + n : "" + n; };
        return (h > 0 ? pad(h) + ":" : "") + pad(m) + ":" + pad(s);
    }

    /** Visible status line in the recordings panel; `showNotification` is only a
     * debug log in this app, so the note is the evidence the user can read. */
    function announce(message) {
        var header = document.querySelector("#recordings-panel .recordings-panel-header");
        var note = header && header.querySelector(".recordings-note");
        if (header && !note) {
            note = document.createElement("div");
            note.className = "recordings-note";
            header.appendChild(note);
        }
        if (note) note.textContent = message;
        if (typeof window.showNotification === "function") window.showNotification(message);
    }
    function setRecordingUI(active) {
        recording.active = active;
        var btn = document.getElementById("record-btn");
        var indicator = document.getElementById("recording-indicator");
        var label = document.getElementById("record-label");
        if (btn) btn.classList.toggle("recording", active);
        if (indicator) indicator.classList.toggle("hidden", !active);
        if (label) label.textContent = active ? "Stop" : "Record";
    }
    function startRecordingTimer() {
        recording.startedAt = Date.now();
        if (recording.timerInterval) clearInterval(recording.timerInterval);
        recording.timerInterval = setInterval(function () {
            var el = document.getElementById("recording-timer");
            if (!el || !recording.startedAt) return;
            el.textContent = formatElapsed(Date.now() - recording.startedAt);
        }, 1000);
    }
    function stopRecordingTimer() {
        if (!recording.timerInterval) return;
        clearInterval(recording.timerInterval);
        recording.timerInterval = null;
    }
    // Audio capture: the local microphone plus every remote participant tile.
    // Remote tiles stay audible (their source also feeds the speakers); only the
    // mix goes to the recorder.
    function closeContext(context) {
        if (!context) return;
        try { context.close(); } catch (e) { console.warn("Meet: close audio context", e); }
    }
    function mixMeetingAudio() {
        var AudioCtx = window.AudioContext || window.webkitAudioContext;
        if (!AudioCtx || typeof window.MediaRecorder !== "function") return null;
        var state = window._meetState || {};
        var context;
        try {
            context = new AudioCtx();
        } catch (e) {
            return null;
        }
        var destination = context.createMediaStreamDestination();
        var sources = 0;
        if (state.localStream && state.localStream.getAudioTracks().length) {
            try {
                context.createMediaStreamSource(state.localStream).connect(destination);
                sources += 1;
            } catch (e) {
                console.warn("Meet: local audio could not be mixed", e);
            }
        }
        var remotes = document.querySelectorAll("#video-grid .remote-video video");
        Array.prototype.forEach.call(remotes, function (video) {
            if (!video.srcObject) return;
            try {
                var source = context.createMediaElementSource(video);
                source.connect(destination);
                source.connect(context.destination);
                sources += 1;
            } catch (e) {
                console.warn("Meet: remote audio could not be mixed", e);
            }
        });
        if (!sources) {
            closeContext(context);
            return null;
        }
        return { context: context, stream: destination.stream };
    }

    function startCapture() {
        var mixed = mixMeetingAudio();
        if (!mixed) return false;
        var mimeType = "";
        if (window.MediaRecorder.isTypeSupported) {
            mimeType = window.MediaRecorder.isTypeSupported("audio/webm;codecs=opus")
                ? "audio/webm;codecs=opus"
                : (window.MediaRecorder.isTypeSupported("audio/webm") ? "audio/webm" : "");
        }
        try {
            capture.media = mimeType
                ? new window.MediaRecorder(mixed.stream, { mimeType: mimeType })
                : new window.MediaRecorder(mixed.stream);
        } catch (e) {
            console.error("Meet: MediaRecorder unavailable", e);
            closeContext(mixed.context);
            return false;
        }
        capture.chunks = [];
        capture.audioContext = mixed.context;
        capture.media.ondataavailable = function (event) {
            if (event.data && event.data.size) capture.chunks.push(event.data);
        };
        capture.media.start(1000);
        return true;
    }

    function releaseCapture() {
        var media = capture.media;
        if (media && media.state !== "inactive") {
            media.onstop = null;
            try { media.stop(); } catch (e) { console.warn("Meet: recorder stop failed", e); }
        }
        capture.media = null;
        capture.chunks = [];
        closeContext(capture.audioContext);
        capture.audioContext = null;
    }

    function stopCapture() {
        return new Promise(function (resolve) {
            var media = capture.media;
            if (!media || media.state === "inactive") {
                releaseCapture();
                resolve(null);
                return;
            }
            media.onstop = function () {
                var blob = capture.chunks.length
                    ? new Blob(capture.chunks, { type: "audio/webm" })
                    : null;
                releaseCapture();
                resolve(blob);
            };
            try {
                media.stop();
            } catch (e) {
                console.warn("Meet: recorder stop failed", e);
                releaseCapture();
                resolve(null);
            }
        });
    }

    function uploadRecording(recordingId, blob) {
        return apiFetch(roomPath("/recordings/" + encodeURIComponent(recordingId) + "/upload"), {
            method: "POST",
            headers: { "Content-Type": blob.type || "audio/webm" },
            body: blob
        });
    }

    function emptyList(list, message) {
        list.innerHTML = "";
        var empty = document.createElement("div");
        empty.className = "recordings-empty";
        empty.textContent = message;
        list.appendChild(empty);
    }

    function renderRecording(r) {
        var status = statusOf(r);
        var ready = status === "ready";
        var labels = {
            recording: t("meet-recording-state-recording", "Recording"),
            processing: t("meet-recording-state-processing", "Processing"),
            ready: t("meet-recording-state-ready", "Ready"), failed: t("meet-recording-state-failed", "Failed")
        };
        var statusText = labels[status] || status;
        var duration = typeof r.duration_seconds === "number"
            ? formatElapsed(r.duration_seconds * 1000) : "—";
        var started = r.started_at && typeof gbFormatDateTime === "function"
            ? gbFormatDateTime(new Date(r.started_at)) : "";
        var id = r.id;
        return (
            '<div class="recording-item">' +
            '<div class="recording-item-info">' +
            '<div class="recording-item-title">' +
            t("meet-recording-item", "Meeting recording") + " · " + statusText +
            "</div>" +
            '<div class="recording-item-meta">' + duration + " · " + started + "</div>" +
            "</div>" +
            '<div class="recording-item-actions">' +
            (ready
                ? '<button title="Play" onclick="playRecording(\'' + id + '\')">' + (window.GBIcons ? window.GBIcons.html("play", 14) : "") + '</button>' +
                  '<button title="Download" onclick="downloadRecording(\'' + id + '\')">' + (window.GBIcons ? window.GBIcons.html("download", 14) : "") + '</button>' +
                  '<button title="' + t("meet-recording-transcribe", "Transcribe") +
                  '" onclick="transcribeRecording(\'' + id + '\')">' + (window.GBIcons ? window.GBIcons.html("pencil", 14) : "") + '</button>'
                : "") +
            '<button class="recording-delete" title="Delete" onclick="deleteRecording(\'' + id + '\')">' + (window.GBIcons ? window.GBIcons.html("trash", 14) : "") + '</button>' +
            "</div>" +
            "</div>"
        );
    }

    window.toggleRecording = async function () {
        var room = roomId();
        if (!room) {
            announce(t("meet-recording-join-first", "Join a meeting to record"));
            return;
        }
        if (!recording.active) {
            try {
                // The server takes the room from the URL; the body only carries
                // the options (the client knows the code, not the room UUID).
                var result = await apiFetch(roomPath("/recording/start"), {
                    method: "POST",
                    body: JSON.stringify({ enable_transcription: true, transcription_language: "en-US" })
                });
                recording.recordingId = result.id;
                var capturing = startCapture();
                setRecordingUI(true);
                startRecordingTimer();
                announce(capturing
                    ? t("meet-recording-started", "Recording started")
                    : t("meet-recording-capture-unavailable", "This browser cannot capture meeting audio"));
            } catch (err) {
                console.error("Failed to start recording:", err);
                announce(t("meet-recording-failed", "Recording failed: { $error }", { error: err.message }));
            }
            return;
        }
        var recordingId = recording.recordingId;
        var blob = await stopCapture();
        setRecordingUI(false);
        stopRecordingTimer();
        recording.recordingId = null;

        try {
            await apiFetch(roomPath("/recording/stop"), {
                method: "POST",
                body: JSON.stringify({ recording_id: recordingId })
            });
            if (blob) {
                await uploadRecording(recordingId, blob);
                announce(t("meet-recording-saved", "Recording saved"));
            } else {
                announce(t("meet-recording-capture-unavailable", "This browser cannot capture meeting audio"));
            }
        } catch (err) {
            console.error("Failed to stop recording:", err);
            announce(t("meet-recording-failed", "Recording failed: { $error }", { error: err.message }));
        }
        loadRecordings();
    };
    window.openRecordingsPanel = function () {
        var panel = document.getElementById("recordings-panel");
        if (panel) panel.classList.remove("hidden");
        loadRecordings();
    };

    window.closeRecordingsPanel = function () {
        var panel = document.getElementById("recordings-panel");
        if (!panel) return;
        panel.classList.add("hidden");
    };

    function mediaUrl(recordingId, download) {
        var token = accessToken();
        var query = (download ? "download=1" : "");
        if (token) query += (query ? "&" : "") + "token=" + encodeURIComponent(token);
        var url = roomPath("/recordings/" + encodeURIComponent(recordingId) + "/file");
        return query ? url + "?" + query : url;
    }

    window.loadRecordings = function () {
        var list = document.getElementById("recordings-list");
        if (!roomId() || !list) return Promise.resolve([]);
        return apiFetch(roomPath("/recordings"))
            .then(function (items) {
                if (!items || !items.length) {
                    emptyList(list, t("meet-recordings-empty", "No recordings yet"));
                    return [];
                }
                list.innerHTML = items.map(renderRecording).join("");
                return items;
            })
            .catch(function (err) {
                console.error("Failed to load recordings:", err);
                emptyList(list, t("meet-recording-load-failed", "Failed to load recordings"));
                return [];
            });
    };

    window.playRecording = function (recordingId) {
        var win = window.open("", "_blank");
        if (!win) {
            announce(t("meet-recording-open-failed", "Allow pop-ups to play the recording"));
            return;
        }
        try { win.opener = null; } catch (e) { if (window.gbLogError) gbLogError(e, "playRecording"); }
        // Build the player with DOM APIs: the URL never becomes markup (#2340).
        win.document.title = t("meet-recording", "Recording");
        var video = win.document.createElement("video");
        video.src = mediaUrl(recordingId, false);
        video.controls = true;
        video.autoplay = true;
        video.style.width = "100%";
        video.style.height = "100vh";
        win.document.body.appendChild(video);
    };

    window.downloadRecording = function (recordingId) {
        window.location.href = mediaUrl(recordingId, true);
    };

    window.transcribeRecording = function (recordingId) {
        if (!roomId() || !recordingId) return Promise.resolve(null);
        var target = document.getElementById("transcription-text");
        if (typeof window.togglePanel === "function") window.togglePanel("transcription");
        if (target) target.textContent = t("meet-recording-transcribing", "Transcribing…");

        return apiFetch(roomPath("/recordings/" + encodeURIComponent(recordingId) + "/transcribe"), {
            method: "POST",
            body: "{}"
        })
            .then(function (result) {
                var text = (result && result.text) || "";
                if (target) {
                    target.textContent = text ||
                        t("meet-recording-transcript-empty", "No speech was recognized in this recording");
                }
                return result;
            })
            .catch(function (err) {
                console.error("Transcription failed:", err);
                if (target) target.textContent = t("meet-recording-transcribe-failed", "Transcription failed: { $error }", { error: err.message });
                announce(t("meet-recording-transcribe-failed", "Transcription failed: { $error }", { error: err.message }));
                return null;
            });
    };

    window.deleteRecording = function (recordingId) {
        if (!(window.GBModal || { confirm: confirm }).confirm(t("meet-recording-delete-confirm", "Delete this recording?"))) return;
        apiFetch(roomPath("/recordings/" + encodeURIComponent(recordingId)), { method: "DELETE" })
            .then(function () {
                announce(t("meet-recording-deleted", "Recording deleted"));
                loadRecordings();
            })
            .catch(function (err) {
                console.error("Failed to delete recording:", err);
                announce(t("meet-recording-failed", "Recording failed: { $error }", { error: err.message }));
            });
    };

    // The Transcribe button in the room header is markup owned by the template;
    // bind it by delegation so a re-injected room keeps the behaviour.
    document.addEventListener("click", function (event) {
        var button = event.target && event.target.closest ? event.target.closest("#transcribe-btn") : null;
        if (!button) return;
        loadRecordings().then(function (items) {
            var ready = (items || []).filter(function (item) { return statusOf(item) === "ready"; });
            if (!ready.length) {
                announce(t("meet-recording-no-ready", "Stop a recording before transcribing"));
                return;
            }
            transcribeRecording(ready[0].id);
        });
    });

    // Close an in-flight recording when leaving the room, so the room is not
    // left with a `recording` row that blocks the next attempt.
    var _origLeaveRoom = window.leaveRoom;
    window.leaveRoom = function () {
        if (recording.active && recording.recordingId) {
            var stoppedId = recording.recordingId;
            apiFetch(roomPath("/recording/stop"), { method: "POST", body: JSON.stringify({ recording_id: stoppedId }) })
                .catch(function (err) { console.warn("Meet: stop on leave failed", err); });
        }
        stopRecordingTimer();
        releaseCapture();
        recording.active = false;
        recording.recordingId = null;
        if (_origLeaveRoom) return _origLeaveRoom.apply(this, arguments);
    };
})();
