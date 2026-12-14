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
            : Promise.resolve(false);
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

    /* #3503 — in-room device switching and keyboard equivalents. The join
       modal owns the pre-join preview; once in the call these selectors apply a
       track change through replaceTrack, never a new join. */
    var ROOM_PANEL_BUTTONS = {
        participants: 'participants-btn',
        chat: 'chat-btn',
        transcription: 'transcribe-btn',
        minutes: 'minutes-btn'
    };
    var roomDevicesTrigger = null;

    function byId(id) { return document.getElementById(id); }

    function isRoomVisible() {
        var room = byId('meeting-room');
        return !!room && !room.classList.contains('hidden');
    }

    function isField(target) {
        return !!(target && target.closest &&
            target.closest('input, textarea, select, [contenteditable="true"], [contenteditable=""]'));
    }

    function syncPanelAria() {
        Object.keys(ROOM_PANEL_BUTTONS).forEach(function (name) {
            var button = byId(ROOM_PANEL_BUTTONS[name]);
            var panel = byId(name + '-panel');
            if (!button || !panel) return;
            button.setAttribute('aria-controls', name + '-panel');
            button.setAttribute('aria-expanded', panel.classList.contains('hidden') ? 'false' : 'true');
        });
    }

    function roomDeviceStatus(text, isError) {
        var node = byId('meet-room-device-status');
        if (!node) return;
        node.textContent = text || '';
        node.setAttribute('data-tone', isError ? 'error' : 'ok');
    }

    function roomDevicePrefs() {
        return {
            audioId: (byId('meet-room-device-mic') || {}).value || '',
            videoId: (byId('meet-room-device-camera') || {}).value || '',
            outputId: (byId('meet-room-device-output') || {}).value || ''
        };
    }

    function fillRoomSelect(id, devices, fallbackLabel) {
        var select = byId(id);
        if (!select) return;
        var previous = select.value;
        select.innerHTML = '';
        var base = document.createElement('option');
        base.value = '';
        base.textContent = fallbackLabel;
        select.appendChild(base);
        devices.forEach(function (device, index) {
            var option = document.createElement('option');
            option.value = device.deviceId;
            option.textContent = device.label || (fallbackLabel + ' ' + (index + 1));
            select.appendChild(option);
        });
        if (previous) select.value = previous;
    }

    function refreshRoomDevices() {
        if (!navigator.mediaDevices || !navigator.mediaDevices.enumerateDevices) {
            roomDeviceStatus(meetT('meet-device-unsupported',
                'This browser cannot use a microphone or camera.'), true);
            return Promise.resolve([]);
        }
        return navigator.mediaDevices.enumerateDevices().then(function (devices) {
            fillRoomSelect('meet-room-device-mic', devices.filter(function (item) {
                return item.kind === 'audioinput';
            }), meetT('meet-device-default-mic', 'System default microphone'));
            fillRoomSelect('meet-room-device-camera', devices.filter(function (item) {
                return item.kind === 'videoinput';
            }), meetT('meet-device-default-camera', 'System default camera'));
            fillRoomSelect('meet-room-device-output', devices.filter(function (item) {
                return item.kind === 'audiooutput';
            }), meetT('meet-device-default-output', 'System default speaker'));
            var saved = (window._meetState && window._meetState.devicePrefs) || {};
            [['meet-room-device-mic', saved.audioId],
                ['meet-room-device-camera', saved.videoId],
                ['meet-room-device-output', saved.outputId]].forEach(function (entry) {
                var select = byId(entry[0]);
                if (!select || !entry[1]) return;
                Array.prototype.forEach.call(select.options, function (option) {
                    if (option.value === entry[1]) select.value = entry[1];
                });
            });
            return devices;
        }).catch(function () {
            roomDeviceStatus(meetT('meet-device-list-failed',
                'Could not list devices. Allow access and refresh.'), true);
            return [];
        });
    }

    function applyRoomOutput(chosen) {
        if (window.MeetDeviceCheck && window.MeetDeviceCheck.applyOutput) {
            window.MeetDeviceCheck.applyOutput(chosen);
        } else {
            document.querySelectorAll('audio, video').forEach(function (node) {
                if (typeof node.setSinkId === 'function') {
                    node.setSinkId(chosen.outputId || '').catch(function (error) { void error; });
                }
            });
        }
        roomDeviceStatus(meetT('meet-device-output-changed', 'Speaker changed.'), false);
    }

    function chooseRoomDevice(kind) {
        var chosen = roomDevicePrefs();
        var state = window._meetState || {};
        state.devicePrefs = chosen;
        if (kind === 'output') {
            applyRoomOutput(chosen);
            return;
        }
        var check = window.MeetDeviceCheck;
        if (!check || typeof check.switchDevice !== 'function') {
            roomDeviceStatus(meetT('meet-device-missing',
                'The selected device is unavailable. Pick another device, retry, or join with limited audio and video.'), true);
            return;
        }
        check.switchDevice(kind, chosen).then(function (ok) {
            roomDeviceStatus(ok
                ? meetT('meet-device-switched', 'Device changed. The call was not restarted.')
                : meetT('meet-device-missing',
                    'The selected device is unavailable. Pick another device, retry, or join with limited audio and video.'),
                !ok);
        });
    }

    function ensureRoomDevices() {
        var top = document.querySelector('#meeting-room .room-controls-top');
        var room = byId('meeting-room');
        if (!top || !room) return false;
        if (!byId('meet-room-devices-btn')) {
            var trigger = document.createElement('button');
            trigger.type = 'button';
            trigger.id = 'meet-room-devices-btn';
            trigger.className = 'control-btn';
            trigger.setAttribute('data-i18n-title', 'meet-device-check');
            trigger.setAttribute('data-i18n-aria-label', 'meet-device-check');
            trigger.title = meetT('meet-device-check', 'Check your devices');
            trigger.setAttribute('aria-label', trigger.title);
            trigger.setAttribute('aria-expanded', 'false');
            trigger.innerHTML = '<svg width="18" height="18" viewBox="0 0 24 24" fill="none" ' +
                'stroke="currentColor" stroke-width="2" aria-hidden="true">' +
                '<line x1="4" y1="6" x2="20" y2="6"></line>' +
                '<line x1="4" y1="12" x2="20" y2="12"></line>' +
                '<line x1="4" y1="18" x2="20" y2="18"></line>' +
                '<circle cx="9" cy="6" r="2" fill="currentColor"></circle>' +
                '<circle cx="15" cy="12" r="2" fill="currentColor"></circle>' +
                '<circle cx="7" cy="18" r="2" fill="currentColor"></circle></svg>';
            trigger.addEventListener('click', function () {
                if (byId('meet-room-devices').hidden) openRoomDevices(trigger);
                else closeRoomDevices();
            });
            top.appendChild(trigger);
        }
        if (!byId('meet-room-devices')) {
            var panel = document.createElement('section');
            panel.id = 'meet-room-devices';
            panel.className = 'meet-room-devices';
            panel.setAttribute('role', 'dialog');
            panel.setAttribute('aria-modal', 'false');
            panel.setAttribute('aria-labelledby', 'meet-room-devices-heading');
            panel.hidden = true;
            panel.innerHTML =
                '<div class="meet-room-devices-head">' +
                '<h4 id="meet-room-devices-heading" data-i18n="meet-device-check">Check your devices</h4>' +
                '<button type="button" class="btn-icon-sm" id="meet-room-devices-close" ' +
                'data-i18n-aria-label="action-close" aria-label="Close">&#10005;</button></div>' +
                '<div class="meet-device-grid">' +
                '<label class="meet-device-field" for="meet-room-device-mic" data-i18n="meet-device-mic">Microphone</label>' +
                '<select id="meet-room-device-mic" class="input-field" data-i18n-aria-label="meet-device-mic"></select>' +
                '<label class="meet-device-field" for="meet-room-device-camera" data-i18n="meet-device-camera">Camera</label>' +
                '<select id="meet-room-device-camera" class="input-field" data-i18n-aria-label="meet-device-camera"></select>' +
                '<label class="meet-device-field" for="meet-room-device-output" data-i18n="meet-device-output">Speaker</label>' +
                '<select id="meet-room-device-output" class="input-field" data-i18n-aria-label="meet-device-output"></select>' +
                '</div>' +
                '<p class="meet-device-status" id="meet-room-device-status" role="status" aria-live="polite"></p>';
            room.appendChild(panel);
            byId('meet-room-devices-close').addEventListener('click', closeRoomDevices);
            byId('meet-room-device-mic').addEventListener('change', function () { chooseRoomDevice('audio'); });
            byId('meet-room-device-camera').addEventListener('change', function () { chooseRoomDevice('video'); });
            byId('meet-room-device-output').addEventListener('change', function () { chooseRoomDevice('output'); });
            if (window.__gbI18nShared && window.__gbI18nShared.translatePage) {
                window.__gbI18nShared.translatePage(panel);
            }
        }
        return true;
    }

    function openRoomDevices(trigger) {
        if (!ensureRoomDevices()) return;
        roomDevicesTrigger = trigger || document.activeElement;
        byId('meet-room-devices').hidden = false;
        byId('meet-room-devices-btn').setAttribute('aria-expanded', 'true');
        refreshRoomDevices();
        var first = byId('meet-room-device-mic');
        if (first) first.focus({ preventScroll: true });
    }

    function closeRoomDevices() {
        var panel = byId('meet-room-devices');
        if (!panel || panel.hidden) return;
        panel.hidden = true;
        var trigger = byId('meet-room-devices-btn');
        if (trigger) trigger.setAttribute('aria-expanded', 'false');
        if (roomDevicesTrigger && document.contains(roomDevicesTrigger)) {
            roomDevicesTrigger.focus({ preventScroll: true });
        }
        roomDevicesTrigger = null;
    }

    function closeOpenPanel() {
        var names = Object.keys(ROOM_PANEL_BUTTONS);
        for (var i = 0; i < names.length; i += 1) {
            var panel = byId(names[i] + '-panel');
            if (panel && !panel.classList.contains('hidden')) {
                window.togglePanel(names[i]);
                return true;
            }
        }
        return false;
    }

    function onRoomKey(event) {
        if (event.defaultPrevented || event.altKey || event.ctrlKey || event.metaKey) return;
        if (!isRoomVisible() || isField(event.target) || document.querySelector('dialog[open]')) return;
        var key = String(event.key || '').toLowerCase();
        if (key === 'escape') {
            var devices = byId('meet-room-devices');
            if (devices && !devices.hidden) {
                event.preventDefault();
                closeRoomDevices();
                return;
            }
            var menu = byId('more-options-menu');
            if (menu) {
                event.preventDefault();
                menu.remove();
                return;
            }
            if (closeOpenPanel()) event.preventDefault();
            return;
        }
        if (key === 'h' && typeof window.toggleHand === 'function') {
            event.preventDefault();
            window.toggleHand();
            return;
        }
        var buttons = {
            m: 'mic-btn',
            v: 'camera-btn',
            s: 'screen-btn',
            c: 'chat-btn',
            p: 'participants-btn',
            r: 'record-btn'
        };
        var id = buttons[key];
        if (!id) return;
        var button = byId(id);
        if (!button || button.disabled) return;
        event.preventDefault();
        button.click();
    }

    function trackFocus(panelId) {
        var panel = byId(panelId);
        if (!panel) return;
        var close = panel.querySelector('.panel-header .btn-icon-sm');
        if (close) close.focus({ preventScroll: true });
    }

    function bootRoomControls() {
        ensureRoomDevices();
        syncPanelAria();
        var shortcuts = {
            'mic-btn': 'M',
            'camera-btn': 'V',
            'screen-btn': 'S',
            'chat-btn': 'C',
            'participants-btn': 'P',
            'record-btn': 'R'
        };
        Object.keys(shortcuts).forEach(function (id) {
            var button = byId(id);
            if (button) button.setAttribute('aria-keyshortcuts', shortcuts[id]);
        });
        document.addEventListener('keydown', onRoomKey);
    }

    var baseTogglePanel = window.togglePanel;
    if (typeof baseTogglePanel === 'function' && !baseTogglePanel.__meetFocus) {
        var lastPanelTrigger = null;
        var wrappedToggle = function (name) {
            var panel = byId(name + '-panel');
            var opening = !!panel && panel.classList.contains('hidden');
            if (opening) lastPanelTrigger = document.activeElement;
            var result = baseTogglePanel.apply(this, arguments);
            syncPanelAria();
            if (opening) {
                trackFocus(lastPanelTrigger, name + '-panel');
            } else if (lastPanelTrigger && document.contains(lastPanelTrigger)) {
                lastPanelTrigger.focus({ preventScroll: true });
                lastPanelTrigger = null;
            }
            return result;
        };
        wrappedToggle.__meetFocus = true;
        window.togglePanel = wrappedToggle;
    }

    var baseLeaveMeeting = window.leaveMeeting;
    if (typeof baseLeaveMeeting === 'function') {
        window.leaveMeeting = function () {
            closeRoomDevices();
            syncPanelAria();
            return baseLeaveMeeting.apply(this, arguments);
        };
    }

    if (document.readyState === 'loading') {
        document.addEventListener('DOMContentLoaded', bootRoomControls);
    } else {
        bootRoomControls();
    }
})();

