(function () {
    "use strict";

    /* #3503 — device check before joining: microphone, camera and output
       selectors with a private preview. Changing a device never rejoins the
       room, the preview always releases its devices, and a denied permission
       offers retry or a limited join instead of a blocking browser alert. */

    var MM = window.GBMeetMessaging;
    if (!MM) return;

    var state = {
        stream: null,
        context: null,
        meter: null,
        starting: false,
        limited: false,
        generation: 0
    };

    function el(id) { return document.getElementById(id); }

    function t(key, fallback, params) {
        if (typeof window.gbT === "function") {
            var value = window.gbT(key, fallback, params || {});
            if (value != null && value !== key) return String(value);
        }
        var text = String(fallback == null ? key : fallback);
        Object.keys(params || {}).forEach(function (name) {
            text = text.split("{" + name + "}").join(String(params[name]));
        });
        return text;
    }

    function mediaState() { return window._meetState || {}; }

    function inRoom() {
        var room = el("meeting-room");
        return !!room && !room.classList.contains("hidden");
    }

    function setStatus(message, tone) {
        var node = el("meet-device-status");
        if (!node) return;
        node.textContent = message || "";
        node.setAttribute("data-tone", tone || "info");
    }

    function refreshDevices() {
        if (!navigator.mediaDevices || !navigator.mediaDevices.enumerateDevices) {
            setStatus(t("meet-device-unsupported", "This browser cannot list microphones or cameras."), "error");
            return Promise.resolve([]);
        }
        return navigator.mediaDevices.enumerateDevices().then(function (devices) {
            var microphones = devices.filter(function (d) { return d.kind === "audioinput"; });
            var cameras = devices.filter(function (d) { return d.kind === "videoinput"; });
            fill("meet-device-mic", microphones,
                t("meet-device-default-mic", "System default microphone"));
            fill("meet-device-camera", cameras,
                t("meet-device-default-camera", "System default camera"));
            fill("meet-device-output", devices.filter(function (d) { return d.kind === "audiooutput"; }),
                t("meet-device-default-output", "System default speaker"));
            applySavedPrefs();
            if (!microphones.length && !cameras.length) {
                setStatus(t("meet-device-missing",
                    "The selected device is unavailable. Pick another device, retry, or join with limited audio and video."), "error");
                showFallbacks(true);
            }
            return devices;
        }).catch(function () {
            setStatus(t("meet-device-list-failed", "Could not list devices. Allow access and refresh."), "error");
            return [];
        });
    }

    function applySavedPrefs() {
        var saved = mediaState().devicePrefs || {};
        [["meet-device-mic", saved.audioId],
            ["meet-device-camera", saved.videoId],
            ["meet-device-output", saved.outputId]].forEach(function (entry) {
            var select = el(entry[0]);
            if (!select || !entry[1]) return;
            var found = false;
            Array.prototype.forEach.call(select.options, function (option) {
                if (option.value === entry[1]) found = true;
            });
            if (found) select.value = entry[1];
        });
    }

    function fill(id, devices, fallbackLabel) {
        var select = el(id);
        if (!select) return;
        var previous = select.value;
        select.innerHTML = "";
        var base = document.createElement("option");
        base.value = "";
        base.textContent = fallbackLabel;
        select.appendChild(base);
        devices.forEach(function (device, index) {
            var option = document.createElement("option");
            option.value = device.deviceId;
            option.textContent = device.label || (fallbackLabel + " " + (index + 1));
            select.appendChild(option);
        });
        if (previous) select.value = previous;
    }

    function prefs() {
        return {
            audioId: (el("meet-device-mic") || {}).value || "",
            videoId: (el("meet-device-camera") || {}).value || "",
            outputId: (el("meet-device-output") || {}).value || ""
        };
    }

    function constraintsFor(chosen) {
        var audio = chosen.audioId ? { deviceId: { exact: chosen.audioId } } : true;
        var video = chosen.videoId ? { deviceId: { exact: chosen.videoId } } : true;
        return { audio: audio, video: video };
    }

    function stopPreview(releaseOnly) {
        // Invalidate a getUserMedia prompt that may still be pending: closing
        // the dialog must release the camera even when permission resolves later.
        state.generation += 1;
        state.starting = false;
        if (state.stream) {
            state.stream.getTracks().forEach(function (track) { track.stop(); });
            state.stream = null;
        }
        var video = el("meet-device-preview");
        if (video) video.srcObject = null;
        if (state.context) {
            state.context.close().catch(function () { /* already closed */ });
            state.context = null;
        }
        if (state.meter) {
            window.clearInterval(state.meter);
            state.meter = null;
        }
        var level = el("meet-device-meter");
        if (level) level.style.width = "0%";
        if (releaseOnly !== true) setStatus("");
    }

    function startMeter(stream) {
        var Ctx = window.AudioContext || window.webkitAudioContext;
        var level = el("meet-device-meter");
        if (!Ctx || !level) return;
        try {
            state.context = new Ctx();
            var source = state.context.createMediaStreamSource(stream);
            var analyser = state.context.createAnalyser();
            analyser.fftSize = 512;
            source.connect(analyser);
            var data = new Uint8Array(analyser.frequencyBinCount);
            state.meter = window.setInterval(function () {
                analyser.getByteFrequencyData(data);
                var sum = 0;
                for (var i = 0; i < data.length; i += 1) sum += data[i];
                var average = sum / data.length / 255;
                level.style.width = Math.min(100, Math.round(average * 180)) + "%";
            }, 120);
        } catch (error) {
            void error;
        }
    }

    function deniedCopy(error) {
        var name = error && error.name ? error.name : "";
        if (name === "NotAllowedError" || name === "PermissionDeniedError" || name === "SecurityError") {
            return t("meet-device-denied",
                "Microphone or camera permission is denied. Allow access in the browser, then retry — or join with limited audio and video.");
        }
        if (name === "NotFoundError" || name === "OverconstrainedError") {
            return t("meet-device-missing",
                "The selected device is unavailable. Pick another device, retry, or join with limited audio and video.");
        }
        return t("meet-device-failed", "Could not start the preview: {error}", {
            error: error && error.message ? error.message : String(error)
        });
    }

    function showFallbacks(show) {
        var retry = el("meet-device-retry");
        var limited = el("meet-device-limited");
        if (retry) retry.hidden = !show;
        if (limited) limited.hidden = !show;
    }

    function startPreview() {
        if (state.starting) return;
        if (!navigator.mediaDevices || !navigator.mediaDevices.getUserMedia) {
            setStatus(t("meet-device-unsupported", "This browser cannot use a microphone or camera."), "error");
            showFallbacks(true);
            return;
        }
        stopPreview(true);
        var generation = state.generation;
        state.starting = true;
        setStatus(t("meet-device-checking", "Checking devices…"));
        navigator.mediaDevices.getUserMedia(constraintsFor(prefs())).then(function (stream) {
            state.starting = false;
            if (generation !== state.generation) {
                stream.getTracks().forEach(function (track) { track.stop(); });
                return;
            }
            state.stream = stream;
            var preview = el("meet-device-preview");
            if (preview) {
                preview.srcObject = stream;
                preview.muted = true;
                preview.play().catch(function () { /* autoplay is muted */ });
            }
            startMeter(stream);
            showFallbacks(false);
            setStatus(t("meet-device-ready", "Devices are ready. You can join."), "ok");
            return refreshDevices();
        }).catch(function (error) {
            if (generation !== state.generation) return;
            state.starting = false;
            stopPreview(true);
            showFallbacks(true);
            setStatus(deniedCopy(error), "error");
        });
    }

    function limitedJoin() {
        state.limited = true;
        var modal = el("join-modal");
        var form = modal ? modal.querySelector("form") : null;
        if (form && typeof form.requestSubmit === "function") {
            form.requestSubmit();
            return;
        }
        mediaState().limitedMedia = true;
        stopPreview();
        if (window.hideModal) window.hideModal("join-modal");
        if (typeof window.enterMeeting === "function") window.enterMeeting();
        else setStatus(t("meet-device-limited-pending", "Join with limited audio and video was selected."));
    }

    function savePrefs() {
        var chosen = prefs();
        mediaState().devicePrefs = chosen;
        mediaState().limitedMedia = !!state.limited;
        if (state.limited) {
            state.limited = false;
            stopPreview();
            return;
        }
        if (state.stream) {
            mediaState().handoffStream = state.stream;
            state.stream = null;
            if (state.context) {
                state.context.close().catch(function () { /* already closed */ });
                state.context = null;
            }
            if (state.meter) {
                window.clearInterval(state.meter);
                state.meter = null;
            }
        }
    }

    function switchDevice(kind, chosen) {
        var current = mediaState();
        if (!navigator.mediaDevices || !navigator.mediaDevices.getUserMedia) {
            return Promise.resolve(false);
        }
        chosen = chosen || prefs();
        current.devicePrefs = chosen;
        var constraints = kind === "audio"
            ? { audio: chosen.audioId ? { deviceId: { exact: chosen.audioId } } : true }
            : { video: chosen.videoId ? { deviceId: { exact: chosen.videoId } } : true };
        return navigator.mediaDevices.getUserMedia(constraints).then(function (stream) {
            var track = (kind === "audio" ? stream.getAudioTracks() : stream.getVideoTracks())[0];
            if (!track) {
                stream.getTracks().forEach(function (item) { item.stop(); });
                return false;
            }
            var peers = current.peerConnections || {};
            var local = current.localStream;
            if (local) {
                Object.keys(peers).forEach(function (id) {
                    var sender = peers[id].getSenders().find(function (item) {
                        return item.track && item.track.kind === kind;
                    });
                    if (sender) sender.replaceTrack(track);
                });
                var previous = local.getTracks().find(function (item) { return item.kind === kind; });
                if (previous) {
                    previous.stop();
                    local.removeTrack(previous);
                }
                local.addTrack(track);
            } else {
                // Joining with limited media left the call without a local stream;
                // adding this track must not send the user back through join.
                local = new MediaStream([track]);
                current.localStream = local;
                Object.keys(peers).forEach(function (id) {
                    try {
                        peers[id].addTrack(track, local);
                    } catch (error) {
                        void error;
                    }
                });
            }
            track.enabled = kind === "audio" ? !current.isMuted : !current.isCameraOff;
            var video = el("local-video");
            if (video) video.srcObject = local;
            setStatus(t("meet-device-switched", "Device changed. The call was not restarted."), "ok");
            return true;
        }).catch(function (error) {
            setStatus(deniedCopy(error), "error");
            return false;
        });
    }

    function closeRoomPanels() {
        ["participants", "chat", "transcription", "minutes"].forEach(function (name) {
            var panel = el(name + "-panel");
            if (panel) panel.classList.add("hidden");
        });
        var room = el("meeting-room");
        if (room) room.classList.remove("room-sidebar-open");
        var more = el("more-options-menu");
        if (more) more.remove();
    }

    function askAboutMeeting() {
        if (!window.GBEntityChat || typeof window.GBEntityChat.mount !== "function") return;
        var roomId = (MM.state && MM.state.roomId) || "";
        var room = MM.roomById && roomId ? MM.roomById(roomId) : null;
        var label = (room && (room.name || room.title)) || (el("room-id") ? el("room-id").textContent : "");
        window.GBEntityChat.mount({
            id: "meet-room",
            title: t("meet-help-title", "Help with this meeting"),
            entity: { type: "app", id: "meet", name: label || t("meet-title", "Meet") },
            context: t("meet-help-context", "Private assistance for this meeting — not posted to attendees"),
            question: t("meet-help-question", "How do I adjust the room panel or my devices?"),
            recheck: function () {
                var still = MM.state && roomId && String(MM.state.roomId) === String(roomId);
                return still
                    ? { allowed: true }
                    : { allowed: false, message: t("meet-help-denied", "This meeting is no longer open.") };
            }
        });
    }

    function injectRoomHelp() {
        var top = document.querySelector("#meeting-room .room-controls-top");
        if (!top || el("meet-room-help")) return;
        var button = document.createElement("button");
        button.type = "button";
        button.id = "meet-room-help";
        button.className = "control-btn";
        button.setAttribute("data-i18n-title", "meet-help-title");
        button.setAttribute("data-i18n-aria-label", "meet-help-title");
        button.title = t("meet-help-title", "Help with this meeting");
        button.setAttribute("aria-label", button.title);
        button.textContent = "?";
        button.addEventListener("click", askAboutMeeting);
        top.appendChild(button);
    }

    function injectDeviceCheck() {
        var modal = el("join-modal");
        if (!modal || el("meet-device-check")) return;
        var form = modal.querySelector("form");
        if (!form) return;
        // The template's older preview had two hardcoded test buttons and no
        // selectors; the injectable block replaces it as the single preview.
        var legacy = modal.querySelector(".preview-container");
        if (legacy) legacy.remove();
        var block = document.createElement("div");
        block.className = "meet-device-check";
        block.id = "meet-device-check";
        block.innerHTML =
            '<div class="meet-device-head">' +
            '<h4 id="meet-device-heading" data-i18n="meet-device-check">Check your devices</h4>' +
            '<button type="button" class="mm-btn" id="meet-device-start" data-i18n="meet-device-start">Test devices</button>' +
            "</div>" +
            '<div class="meet-device-preview"><video id="meet-device-preview" autoplay muted playsinline></video>' +
            '<div class="meet-device-level" aria-hidden="true"><span id="meet-device-meter"></span></div></div>' +
            '<div class="meet-device-grid">' +
            '<label class="meet-device-field" for="meet-device-mic" data-i18n="meet-device-mic">Microphone</label>' +
            '<select id="meet-device-mic" class="input-field" data-i18n-aria-label="meet-device-mic"></select>' +
            '<label class="meet-device-field" for="meet-device-camera" data-i18n="meet-device-camera">Camera</label>' +
            '<select id="meet-device-camera" class="input-field" data-i18n-aria-label="meet-device-camera"></select>' +
            '<label class="meet-device-field" for="meet-device-output" data-i18n="meet-device-output">Speaker</label>' +
            '<select id="meet-device-output" class="input-field" data-i18n-aria-label="meet-device-output"></select>' +
            "</div>" +
            '<p class="meet-device-status" id="meet-device-status" role="status" aria-live="polite"></p>' +
            '<div class="meet-device-actions">' +
            '<button type="button" class="btn-secondary" id="meet-device-retry" hidden data-i18n="meet-device-retry">Retry</button>' +
            '<button type="button" class="btn-secondary" id="meet-device-limited" hidden data-i18n="meet-device-limited">Join with limited audio and video</button>' +
            "</div>";
        var anchor = modal.querySelector(".modal-actions");
        if (anchor && anchor.parentNode === form) form.insertBefore(block, anchor);
        else form.appendChild(block);
        if (window.__gbI18nShared && window.__gbI18nShared.translatePage) {
            window.__gbI18nShared.translatePage(block);
        }

        var start = el("meet-device-start");
        if (start) start.addEventListener("click", startPreview);
        var retry = el("meet-device-retry");
        if (retry) retry.addEventListener("click", startPreview);
        var limited = el("meet-device-limited");
        if (limited) limited.addEventListener("click", limitedJoin);
        ["meet-device-mic", "meet-device-camera", "meet-device-output"].forEach(function (id) {
            var select = el(id);
            if (!select) return;
            select.addEventListener("change", function () {
                if (id === "meet-device-output") {
                    applyOutput();
                    return;
                }
                if (inRoom()) switchDevice(id === "meet-device-mic" ? "audio" : "video");
                else if (state.stream) startPreview();
            });
        });
        modal.addEventListener("close", function () {
            state.limited = false;
            stopPreview();
        });
        modal.addEventListener("cancel", function () { stopPreview(); });
        form.addEventListener("submit", savePrefs, true);
        refreshDevices();
    }

    function applyOutput(chosen) {
        chosen = chosen || prefs();
        var media = document.querySelectorAll("audio, video");
        media.forEach(function (node) {
            if (typeof node.setSinkId !== "function") return;
            var target = chosen.outputId || "";
            node.setSinkId(target).catch(function () { /* not supported for this element */ });
        });
        setStatus(t("meet-device-output-changed", "Speaker changed."), "ok");
    }

    function boot() {
        injectDeviceCheck();
        injectRoomHelp();
    }

    var leaveMeeting = window.leaveMeeting;
    if (typeof leaveMeeting === "function") {
        window.leaveMeeting = function () {
            stopPreview();
            closeRoomPanels();
            if (typeof window.GBEntityChat === "object" && window.GBEntityChat.closeMount) {
                window.GBEntityChat.closeMount();
            }
            return leaveMeeting.apply(this, arguments);
        };
    }

    var baseShowModal = window.showModal;
    if (typeof baseShowModal === "function") {
        window.showModal = function (id) {
            // Labels only become readable after permission, so refresh on open.
            if (id === "join-modal") refreshDevices();
            return baseShowModal.apply(this, arguments);
        };
    }

    window.MeetDeviceCheck = {
        start: startPreview,
        stop: stopPreview,
        refresh: refreshDevices,
        prefs: prefs,
        switchDevice: switchDevice,
        applyOutput: applyOutput
    };

    if (document.readyState === "loading") {
        document.addEventListener("DOMContentLoaded", boot);
    } else {
        boot();
    }
})();
