(function () {
    "use strict";

    function meetT(key, fallback, params) {
        return window.gbT ? window.gbT(key, fallback, params) : fallback;
    }

    window.showModal = function(id) {
        var modal = document.getElementById(id);
        if (modal) modal.showModal();
    };

    window.hideModal = function(id) {
        var modal = document.getElementById(id);
        if (modal) modal.close();
    };

    window.togglePanel = function(name) {
        // #3377 — the panel list includes the meeting's Minutes.
        var panels = ['participants', 'chat', 'transcription', 'minutes', 'polls'];
        panels.forEach(function(p) {
            var panel = document.getElementById(p + '-panel');
            if (panel) {
                if (p === name) {
                    panel.classList.toggle('hidden');
                } else {
                    panel.classList.add('hidden');
                }
            }
        });
        if (name === 'minutes' && window.loadMeetMinutes) window.loadMeetMinutes();
        if (name === 'polls' && window.refreshMeetPolls) window.refreshMeetPolls();
        var room = document.getElementById('meeting-room');
        if (room) {
            var anyOpen = panels.some(function(p) {
                var panel = document.getElementById(p + '-panel');
                return panel && !panel.classList.contains('hidden');
            });
            room.classList.toggle('room-sidebar-open', anyOpen);
        }
    };

    window.showReactions = function() {
        var popup = document.getElementById('reactions-popup');
        if (popup) popup.classList.toggle('hidden');
    };

    var previewAttempt = null;

    function stopVideoTest() {
        var current = previewAttempt;
        if (!current) return;
        previewAttempt = null;
        if (current.dialog) current.dialog.removeEventListener("close", stopVideoTest);
        if (current.stream) {
            current.stream.getTracks().forEach(function (track) { track.stop(); });
            if (current.preview.srcObject === current.stream) current.preview.srcObject = null;
        }
    }
    window.GBMeetInternal.stopVideoTest?.();
    window.GBMeetInternal.stopVideoTest = stopVideoTest;

    window.testVideo = async function() {
        stopVideoTest();
        var preview = document.getElementById('preview-video');
        if (!preview) return;
        var dialog = preview.closest("dialog");
        if (dialog && !dialog.open) return;
        var attempt = { preview: preview, dialog: dialog };
        previewAttempt = attempt;
        if (dialog) dialog.addEventListener("close", stopVideoTest, { once: true });
        try {
            var stream = await navigator.mediaDevices.getUserMedia({ video: true });
            if (previewAttempt !== attempt || !preview.isConnected || (dialog && !dialog.open)) {
                stream.getTracks().forEach(function (track) { track.stop(); });
                if (previewAttempt === attempt) stopVideoTest();
                return;
            }
            attempt.stream = stream;
            preview.srcObject = stream;
        } catch (err) {
            if (previewAttempt === attempt) stopVideoTest();
            console.error('Error testing video:', err);
        }
    };

    window.testAudio = function() {
        try {
            var AudioCtx = window.AudioContext || window.webkitAudioContext;
            if (!AudioCtx) {
                if (window.showNotification) window.showNotification('Audio not supported');
                return;
            }
            var ctx = new AudioCtx();
            var osc = ctx.createOscillator();
            var gain = ctx.createGain();
            gain.gain.value = 0.05;
            osc.type = 'sine';
            osc.frequency.value = 440;
            osc.connect(gain);
            gain.connect(ctx.destination);
            osc.start();
            setTimeout(function () {
                try {
                    osc.stop();
                    ctx.close();
                } catch (e) { window.gbLogError ? gbLogError(e, "setTimeout") : console.error("setTimeout", e); }
            }, 350);
            if (window.showNotification) window.showNotification('Playing test tone...');
        } catch (err) {
            console.error('Audio test failed:', err);
            if (window.showNotification) window.showNotification('Audio test failed');
        }
    };

    window.toggleFullscreen = function() {
        var room = document.getElementById('meeting-room');
        if (!room) return;
        if (window.GBInputMode) {
            if (window.GBInputMode.isActive('meet-fullscreen')) {
                window.GBInputMode.exit('meet-fullscreen', { reason: 'button' });
                return;
            }
            window.GBInputMode.enter({
                name: 'meet-fullscreen',
                labelKey: 'input-mode-destination-meeting',
                labelFallback: 'Meeting',
                destination: meetT('meet-input-destination', 'the meeting'),
                keyboard: false,
                fullscreen: true,
                fullscreenElement: room,
                exitOnFullscreenLoss: true,
                exitLabelKey: 'window-exit-fullscreen',
                exitFallback: 'Exit fullscreen'
            });
            return;
        }
        if (document.fullscreenElement) {
            document.exitFullscreen();
        } else if (room.requestFullscreen) {
            room.requestFullscreen();
        }
    };

    window.showMoreOptions = function() {
        var existing = document.getElementById('more-options-menu');
        if (existing) {
            existing.remove();
            return;
        }
        var menu = document.createElement('div');
        menu.id = 'more-options-menu';
        menu.className = 'more-options-menu';
        menu.innerHTML = [
            '<button type="button" onclick="copyMeetingLink()">Copy meeting link</button>',
            '<button type="button" onclick="toggleFullscreen()">Toggle fullscreen</button>',
            '<button type="button" onclick="togglePanel(\'transcription\')">Toggle transcription</button>',
            '<button type="button" onclick="showMoreOptions()">Close</button>',
        ].join('');
        document.body.appendChild(menu);
        var btn = document.getElementById('more-btn');
        if (btn) {
            var r = btn.getBoundingClientRect();
            menu.style.position = 'fixed';
            menu.style.right = window.innerWidth - r.right + 'px';
            menu.style.bottom = window.innerHeight - r.top + 8 + 'px';
        }
    };

    window.showNotification = function(message) {
        // #3351 — feedback must be visible: the old handler only logged, so a
        // failed invite looked exactly like a successful one.
        if (typeof window.meetInviteToast === 'function') {
            window.meetInviteToast(meetT('meet-notification', 'Notice'), message, 'info');
            return;
        }
        if (window.GBToasts && typeof window.GBToasts.show === 'function') {
            window.GBToasts.show(meetT('meet-notification', 'Notice'), message, 'info');
            return;
        }
        gbLog.debug('Notification:', message);
    };
})();
