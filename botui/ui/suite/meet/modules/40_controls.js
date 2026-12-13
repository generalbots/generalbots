(function () {
    "use strict";
    var M = window.GBMeetInternal;
    var sendSignal = M.sendSignal, addChatMessage = M.addChatMessage;
    var showFloatingReaction = M.showFloatingReaction;

    window.toggleMic = function() {
        var state = window._meetState;
        if (state.localStream) {
            var audioTrack = state.localStream.getAudioTracks()[0];
            if (audioTrack) {
                audioTrack.enabled = !audioTrack.enabled;
                state.isMuted = !audioTrack.enabled;
                var btn = document.getElementById('mic-btn');
                if (btn) btn.classList.toggle('muted', state.isMuted);
                sendSignal({ type: 'mute', muted: state.isMuted });
            }
        }
    };

    window.toggleCamera = function() {
        var state = window._meetState;
        if (state.localStream) {
            var videoTrack = state.localStream.getVideoTracks()[0];
            if (videoTrack) {
                videoTrack.enabled = !videoTrack.enabled;
                state.isCameraOff = !videoTrack.enabled;
                var btn = document.getElementById('camera-btn');
                if (btn) btn.classList.toggle('muted', state.isCameraOff);
            }
        }
    };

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

        sendSignal({ type: 'screen_share_stop' });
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
        var question = meetT('input-mode-share-confirm',
            'You are sharing your screen with the meeting. Stop sharing?');
        var confirmed = window.GBInputMode
            ? window.GBInputMode.confirm(question)
            : Promise.resolve(window.confirm(question));
        confirmed.then(function(ok) {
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

        try {
            var screenStream = await navigator.mediaDevices.getDisplayMedia({ video: true });
            state.screenStream = screenStream;
            state.isScreenSharing = true;

            var screenTrack = screenStream.getVideoTracks()[0];
            if (screenTrack) {
                screenTrack.onended = function() {
                    if (window._meetState.isScreenSharing) stopScreenShare();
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
            console.error('Screen share failed:', err);
        }
    };

    window.sendChatMessage = function() {
        var input = document.getElementById('chat-input');
        if (!input) return;
        var message = input.value.trim();
        if (!message) return;

        sendSignal({ type: 'chat_message', content: message });
        addChatMessage('You', message);
        input.value = '';
    };

    window.toggleHand = function() {
        var state = window._meetState;
        state.isHandRaised = !state.isHandRaised;
        sendSignal({ type: 'raise_hand' });
    };

    window.sendReaction = function(emoji) {
        sendSignal({ type: 'reaction', emoji: emoji });
        showFloatingReaction(emoji);
        var popup = document.getElementById('reactions-popup');
        if (popup) popup.classList.add('hidden');
    };
})();
