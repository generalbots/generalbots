"use strict";

// Each media kind has its own latest request within a single call.
window.GBMeetInternal.deviceSwitcher = function (prefs, setStatus, deniedCopy, t) {
    var attempts = Object.create(null);
    return function switchDevice(kind, chosen) {
        var current = window._meetState;
        var joining = current?.joinAttempt;
        if (!joining || !["audio", "video"].includes(kind) || !navigator.mediaDevices?.getUserMedia) {
            return Promise.resolve(false);
        }
        var request = attempts[kind] = {};
        function active() {
            return attempts[kind] === request && window._meetState === current && current.joinAttempt === joining;
        }
        chosen = chosen || prefs();
        current.devicePrefs = chosen;
        var constraints = kind === "audio"
            ? { audio: chosen.audioId ? { deviceId: { exact: chosen.audioId } } : true }
            : { video: chosen.videoId ? { deviceId: { exact: chosen.videoId } } : true };
        return navigator.mediaDevices.getUserMedia(constraints).then(function (stream) {
            var track = (kind === "audio" ? stream.getAudioTracks() : stream.getVideoTracks())[0];
            if (!track || !active()) {
                stream.getTracks().forEach(function (item) { item.stop(); });
                return false;
            }
            // Apply mute before handing a new track to any peer.
            track.enabled = kind === "audio" ? !current.isMuted : !current.isCameraOff;
            var local = current.localStream || new MediaStream();
            var previous = local.getTracks().find(function (item) { return item.kind === kind; });
            if (previous) {
                previous.stop();
                local.removeTrack(previous);
            }
            local.addTrack(track);
            current.localStream = local;
            var sharing = kind === "video" && current.isScreenSharing;
            var peers = current.peerConnections || {};
            if (!sharing) Object.keys(peers).forEach(function (id) {
                try {
                    var sender = peers[id].getSenders().find(function (item) {
                        return item.track && item.track.kind === kind;
                    });
                    if (sender) {
                        Promise.resolve(sender.replaceTrack(track)).catch(function (error) {
                            if (active()) setStatus(deniedCopy(error), "error");
                        });
                    } else {
                        peers[id].addTrack(track, local);
                    }
                } catch (error) {
                    if (active()) setStatus(deniedCopy(error), "error");
                }
            });
            var video = document.getElementById("local-video");
            if (video) video.srcObject = local;
            setStatus(t("meet-device-switched", "Device changed. The call was not restarted."), "ok");
            return true;
        }).catch(function (error) {
            if (active()) setStatus(deniedCopy(error), "error");
            return false;
        });
    };
};
