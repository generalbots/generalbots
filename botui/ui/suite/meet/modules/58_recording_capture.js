"use strict";

window.GBMeetInternal.createRecordingCapture = function () {
    var active = null;

    function release() {
        var take = active;
        active = null;
        if (!take) return;
        var media = take.media;
        if (media) {
            media.onstop = media.ondataavailable = media.onerror = null;
            if (media.state !== "inactive") {
                try { media.stop(); } catch (error) { /* shutting down */ }
            }
        }
        if (take.timer) clearTimeout(take.timer);
        if (take.destination) {
            take.destination.stream.getTracks().forEach(function (track) { track.stop(); });
        }
        if (take.context) take.context.close().catch(function () { /* already closed */ });
        take.chunks.length = 0;
        if (take.resolve) take.resolve(null);
    }

    function start() {
        release();
        var Context = window.AudioContext || window.webkitAudioContext;
        if (!Context || !window.MediaRecorder) return false;
        var take = active = { chunks: [], sources: [] };
        try {
            take.context = new Context();
            take.destination = take.context.createMediaStreamDestination();
            function mix(stream) {
                if (!stream?.getAudioTracks?.().length) return;
                var source = take.context.createMediaStreamSource(stream);
                source.connect(take.destination);
                take.sources.push(source);
            }
            mix(window._meetState?.localStream);
            document.querySelectorAll("#video-grid .remote-video video").forEach(function (video) {
                mix(video.srcObject);
            });
            if (!take.sources.length) { release(); return false; }
            var type = ["audio/webm;codecs=opus", "audio/webm"].find(function (mime) {
                return window.MediaRecorder.isTypeSupported?.(mime);
            });
            var media = take.media = new window.MediaRecorder(take.destination.stream,
                type ? { mimeType: type } : undefined);
            media.ondataavailable = function (event) {
                if (active === take && event.data?.size) take.chunks.push(event.data);
            };
            media.onerror = function () { if (active === take) release(); };
            media.start(1000);
            return true;
        } catch (error) {
            release();
            return false;
        }
    }

    function stop() {
        var take = active;
        if (!take || take.media.state === "inactive") { release(); return Promise.resolve(null); }
        return new Promise(function (resolve) {
            take.resolve = resolve;
            take.media.onstop = function () {
                if (active !== take) return;
                var blob = take.chunks.length ? new Blob(take.chunks, { type: "audio/webm" }) : null;
                take.resolve = null;
                release();
                resolve(blob);
            };
            take.timer = setTimeout(function () { if (active === take) release(); }, 10000);
            try { take.media.stop(); } catch (error) { release(); }
        });
    }

    return { start: start, stop: stop, release: release };
};
