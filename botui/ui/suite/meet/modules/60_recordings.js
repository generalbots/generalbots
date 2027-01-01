(function () {
    "use strict";

    var recording = {
        active: false,
        recordingId: null,
        startedAt: null,
        timerInterval: null
    };

    var capture = window.GBMeetInternal.createRecordingCapture();
    var pending = null;
    function t(key, fallback, params) {
        return typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
    }
    function apiFetch(url, options) {
        options = options || {};
        options.headers = Object.assign({ "Content-Type": "application/json" }, options.headers || {});
        options.mode = "same-origin";
        options.credentials = "same-origin";
        options.redirect = "error";
        options.cache = "no-store";
        var request = window.GBSession?.fetch ? window.GBSession.fetch(url, options) : fetch(url, options);
        return request.then(function (resp) {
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
    var generation = 0, listing = 0, transcription = 0;
    function owner() {
        return JSON.stringify([generation, roomId(), window._meetState?.participantId,
            window.GBSession?.credentialVersion?.(), window.__GB_SESSION__?.user_id]);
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
        if (btn) {
            btn.classList.toggle("recording", active);
            btn.setAttribute("aria-pressed", active ? "true" : "false");
            btn.title = active
                ? t("meet-record-stop", "Stop recording")
                : t("meet-record-title", "Record Meeting");
        }
        if (indicator) indicator.classList.toggle("hidden", !active);
        if (label) label.textContent = active
            ? t("meet-record-stop", "Stop recording")
            : t("meet-record", "Record");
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
        var active = owner();
        function element(parent, name, cls, text) {
            var node = document.createElement(name);
            if (cls) node.className = cls;
            if (text) node.textContent = text;
            if (parent) parent.appendChild(node);
            return node;
        }
        var row = element(null, "div", "recording-item");
        var info = element(row, "div", "recording-item-info");
        element(info, "div", "recording-item-title", t("meet-recording-item", "Meeting recording") + " · " + statusText);
        element(info, "div", "recording-item-meta", duration + " · " + started);
        var actions = element(row, "div", "recording-item-actions");
        function action(label, icon, callback, cls) {
            var button = element(actions, "button", cls);
            button.type = "button";
            button.title = label;
            button.setAttribute("aria-label", label);
            if (window.GBIcons) button.innerHTML = window.GBIcons.html(icon, 14);
            else button.textContent = label;
            button.addEventListener("click", function () {
                if (active === owner() && row.isConnected && r.id) callback(r.id);
            });
        }
        var hasFile = Boolean(r.file_url || r.download_url);
        if (ready && hasFile) {
            action("Play", "play", window.playRecording);
            action("Download", "download", window.downloadRecording);
            action(t("meet-recording-transcribe", "Transcribe"), "pencil", window.transcribeRecording);
        }
        action(t("meet-call-transcript", "Transcript"), "file-text", window.viewSavedTranscript);
        action("Delete", "trash", window.deleteRecording, "recording-delete");
        return row;
    }

    function stopRequest(url, id) {
        return apiFetch(url, { method: "POST", body: JSON.stringify({ recording_id: id }) });
    }

    function login() {
        return JSON.stringify([window.GBSession?.credentialVersion?.(), window.__GB_SESSION__?.user_id]);
    }

    window.toggleRecording = async function () {
        if (pending) return;
        if (!roomId()) {
            announce(t("meet-recording-join-first", "Join a meeting to record"));
            return;
        }
        var active = owner(), account = login();
        var operation = pending = {};
        var stopUrl = roomPath("/recording/stop");
        function current() { return pending === operation && active === owner(); }
        try {
            if (!recording.active) {
                var result = await apiFetch(roomPath("/recording/start"), {
                    method: "POST",
                    body: JSON.stringify({ enable_transcription: true, transcription_language: "en-US" })
                });
                if (!result?.id) throw new Error("No recording ID");
                if (!current() || !capture.start()) {
                    if (account === login()) await stopRequest(stopUrl, result.id);
                    if (current()) announce(t("meet-recording-capture-unavailable", "This browser cannot capture meeting audio"));
                    return;
                }
                recording.owner = active;
                recording.recordingId = result.id;
                setRecordingUI(true);
                startRecordingTimer();
                announce(t("meet-recording-started", "Recording started"));
                return;
            }
            if (recording.owner !== active) {
                clearRecording();
                return;
            }
            var recordingId = recording.recordingId;
            var blob = await capture.stop();
            if (!current()) return;
            clearRecording();
            await stopRequest(stopUrl, recordingId);
            if (!current()) return;
            if (blob) {
                await uploadRecording(recordingId, blob);
                if (current()) announce(t("meet-recording-saved", "Recording saved"));
            } else {
                announce(t("meet-recording-capture-unavailable", "This browser cannot capture meeting audio"));
            }
            if (current()) loadRecordings();
        } catch (error) {
            if (current()) announce(t("meet-recording-failed", "Recording failed: { $error }", { error: error.message }));
        } finally {
            if (pending === operation) pending = null;
        }
    };

    function clearRecording() {
        stopRecordingTimer();
        capture.release();
        setRecordingUI(false);
        recording.recordingId = null;
        recording.owner = null;
    }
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

    function openFile(recordingId, popup) {
        var path = roomPath("/recordings/" + encodeURIComponent(recordingId) + "/file");
        return window.GBMeetInternal.openRecordingFile(path, popup, function (error) {
            announce(t("meet-recording-failed", "Recording failed: { $error }", { error: error.message }));
        });
    }

    window.loadRecordings = function () {
        var list = document.getElementById("recordings-list");
        if (!roomId() || !list) return Promise.resolve([]);
        var active = owner(), request = ++listing;
        return apiFetch(roomPath("/recordings"))
            .then(function (items) {
                if (active !== owner() || request !== listing || !list.isConnected) return [];
                if (!items || !items.length) {
                    emptyList(list, t("meet-recordings-empty", "No recordings yet"));
                    return [];
                }
                list.replaceChildren();
                items.forEach(function (item) { list.appendChild(renderRecording(item)); });
                return items;
            })
            .catch(function (err) {
                if (active !== owner() || request !== listing) return [];
                console.error("Failed to load recordings:", err);
                emptyList(list, t("meet-recording-load-failed", "Failed to load recordings"));
                return [];
            });
    };

    window.playRecording = function (recordingId) {
        var win = window.GBOpen.popup("about:blank");
        if (!win) {
            announce(t("meet-recording-open-failed", "Allow pop-ups to play the recording"));
            return;
        }
        win.document.title = t("meet-recording", "Recording");
        return openFile(recordingId, win);
    };

    window.downloadRecording = function (recordingId) {
        return openFile(recordingId, null);
    };

    window.viewSavedTranscript = function (recordingId) {
        if (!roomId() || !recordingId) return;
        var active = owner(), request = ++transcription;
        var target = document.getElementById("transcription-text");
        if (!target) return;
        window.closeRecordingsPanel();
        if (document.getElementById("transcription-panel")?.classList.contains("hidden")) {
            window.togglePanel("transcription");
        }
        target.textContent = "…";
        return apiFetch(roomPath("/recordings/" + encodeURIComponent(recordingId) + "/transcription"))
            .then(function (result) {
                if (active === owner() && request === transcription) target.textContent = result.text;
            }).catch(function (err) {
                if (active === owner() && request === transcription) target.textContent = err.message;
            });
    };

    window.transcribeRecording = function (recordingId) {
        if (!roomId() || !recordingId) return Promise.resolve(null);
        var active = owner(), request = ++transcription;
        var target = document.getElementById("transcription-text");
        if (typeof window.togglePanel === "function") window.togglePanel("transcription");
        if (target) target.textContent = t("meet-recording-transcribing", "Transcribing…");

        return apiFetch(roomPath("/recordings/" + encodeURIComponent(recordingId) + "/transcribe"), {
            method: "POST",
            body: "{}"
        })
            .then(function (result) {
                if (active !== owner() || request !== transcription) return null;
                var text = (result && result.text) || "";
                if (target) {
                    target.textContent = text ||
                        t("meet-recording-transcript-empty", "No speech was recognized in this recording");
                }
                return result;
            })
            .catch(function (err) {
                if (active !== owner() || request !== transcription) return null;
                console.error("Transcription failed:", err);
                if (target) target.textContent = t("meet-recording-transcribe-failed", "Transcription failed: { $error }", { error: err.message });
                announce(t("meet-recording-transcribe-failed", "Transcription failed: { $error }", { error: err.message }));
                return null;
            });
    };

    window.deleteRecording = async function (recordingId) {
        var active = owner();
        if (!await (window.GBModal || { confirm: confirm }).confirm(t("meet-recording-delete-confirm", "Delete this recording?"))) return;
        if (active !== owner() || !roomId() || !recordingId) return;
        return apiFetch(roomPath("/recordings/" + encodeURIComponent(recordingId)), { method: "DELETE" })
            .then(function () {
                if (active !== owner()) return;
                announce(t("meet-recording-deleted", "Recording deleted"));
                loadRecordings();
            })
            .catch(function (err) {
                if (active !== owner()) return;
                console.error("Failed to delete recording:", err);
                announce(t("meet-recording-failed", "Recording failed: { $error }", { error: err.message }));
            });
    };

    document.addEventListener("click", function (event) {
        var button = event.target && event.target.closest ? event.target.closest("#transcribe-btn") : null;
        if (!button) return;
        var active = owner();
        loadRecordings().then(function (items) {
            if (active !== owner()) return;
            var ready = (items || []).filter(function (item) { return statusOf(item) === "ready"; });
            if (!ready.length) {
                announce(t("meet-recording-no-ready", "Stop a recording before transcribing"));
                return;
            }
            transcribeRecording(ready[0].id);
        });
    });

    var _origLeaveRoom = window.leaveRoom;
    window.leaveRoom = function () {
        var sameRoom = recording.owner === owner();
        generation++;
        pending = null;
        document.getElementById("recordings-list")?.replaceChildren();
        document.getElementById("transcription-text")?.replaceChildren();
        window.GBMeetInternal.releaseRecordingFiles();
        if (sameRoom && recording.active && recording.recordingId) {
            stopRequest(roomPath("/recording/stop"), recording.recordingId)
                .catch(function (err) { console.warn("Meet: stop on leave failed", err); });
        }
        clearRecording();
        if (_origLeaveRoom) return _origLeaveRoom.apply(this, arguments);
    };
})();
