"use strict";

(function () {
    var M = window.GBMeetInternal;
    var sendSignal = M.sendSignal;

    function meetT(key, fallback) {
        return window.gbT ? window.gbT(key, fallback) : fallback;
    }

    function updateScreenButton() {
        var state = window._meetState;
        var btn = document.getElementById('screen-btn');
        if (!btn) return;
        btn.classList.toggle('muted', !!state.isScreenSharing);
        btn.setAttribute('aria-pressed', state.isScreenSharing ? 'true' : 'false');
        btn.setAttribute('title', state.isScreenSharing
            ? meetT('input-mode-share-stop', 'Stop sharing')
            : meetT('input-mode-destination-share', 'Screen sharing'));
        btn.setAttribute('aria-label', btn.getAttribute('title'));
    }

    function stopScreenShare() {
        var state = window._meetState;
        if (!state.isScreenSharing && !state.screenStream) return;
        if (state.screenStream) {
            state.screenStream.getTracks().forEach(function(track) { track.stop(); });
            state.screenStream = null;
        }

        if (state.localStream) {
            var videoTrack = state.localStream.getVideoTracks()[0];
            if (videoTrack) {
                Object.keys(state.peerConnections).forEach(function(id) {
                    var sender = state.peerConnections[id].getSenders().find(function(s) {
                        return s.track && s.track.kind === 'video';
                    });
                    if (sender) sender.replaceTrack(videoTrack);
                });
            }
        }

        try { sendSignal({ type: 'screen_share_stop' }); } catch (e) { /* room closed */ }
        state.isScreenSharing = false;
        updateScreenButton();
        if (window.GBInputMode) {
            window.GBInputMode.exit('meet-share', { reason: 'internal' });
        }
    }

    function enterShareMode() {
        var state = window._meetState;
        if (!window.GBInputMode || !state.isScreenSharing) return;
        window.GBInputMode.enter({
            name: 'meet-share',
            labelKey: 'input-mode-share-active',
            labelFallback: 'Sharing your screen',
            destination: meetT('meet-input-destination', 'the meeting'),
            keyboard: false,
            exitLabelKey: 'input-mode-share-stop',
            exitFallback: 'Stop sharing',
            onExit: function(reason) {
                if (reason === 'internal') return;
                requestStopScreenShare();
            }
        });
    }

    function requestStopScreenShare() {
        var state = window._meetState;
        var sharing = state.screenStream;
        var question = meetT('input-mode-share-confirm',
            'You are sharing your screen with the meeting. Stop sharing?');
        var confirmed = window.GBInputMode
            ? window.GBInputMode.confirm(question)
            : Promise.resolve(false);
        confirmed.then(function(ok) {
            if (!sharing || sharing !== state.screenStream || window._meetState !== state) return;
            if (ok) stopScreenShare();
            else if (state.isScreenSharing) enterShareMode();
        });
    }

    window.toggleScreenShare = async function() {
        var state = window._meetState;

        if (state.isScreenSharing) {
            requestStopScreenShare();
            return;
        }

        var joining = state.joinAttempt;
        if (!joining || !state.roomId || state.shareRequest) return;
        var request = state.shareRequest = {};
        try {
            var screenStream = await navigator.mediaDevices.getDisplayMedia({ video: true });
            if (window._meetState !== state || joining !== state.joinAttempt ||
                request !== state.shareRequest || !screenStream.getVideoTracks().length) {
                screenStream.getTracks().forEach(function(track) { track.stop(); });
                return;
            }
            state.screenStream = screenStream;
            state.isScreenSharing = true;

            var screenTrack = screenStream.getVideoTracks()[0];
            if (screenTrack) {
                screenTrack.onended = function() {
                    if (window._meetState === state && state.screenStream === screenStream) stopScreenShare();
                };
            }

            Object.keys(state.peerConnections).forEach(function(id) {
                var sender = state.peerConnections[id].getSenders().find(function(s) {
                    return s.track && s.track.kind === 'video';
                });
                if (sender) sender.replaceTrack(screenTrack);
            });

            sendSignal({ type: 'screen_share_start' });
            updateScreenButton();
            enterShareMode();
        } catch (err) {
            if (screenStream && state.screenStream === screenStream) stopScreenShare();
            if (joining === state.joinAttempt) console.error('Screen share failed:', err);
        } finally {
            if (request === state.shareRequest) state.shareRequest = null;
        }
    };

    M.resetShareButton = updateScreenButton;
})();
