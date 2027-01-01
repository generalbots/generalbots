(function () {
    "use strict";
    var M = window.GBMeetInternal;
    var generateId = M.generateId, fetchIceServers = M.fetchIceServers;
    var sendSignal = M.sendSignal, addChatMessage = M.addChatMessage;
    var createOffer = M.createOffer, handleOffer = M.handleOffer;
    var handleAnswer = M.handleAnswer, handleIceCandidate = M.handleIceCandidate;
    var removeRemoteVideo = M.removeRemoteVideo, showFloatingReaction = M.showFloatingReaction;
    var startTimer = M.startTimer, stopTimer = M.stopTimer;

    function loadChatHistory(roomId) {
        var container = document.getElementById('chat-messages');
        var send = window.GBSession && typeof window.GBSession.fetch === 'function'
            ? window.GBSession.fetch.bind(window.GBSession)
            : (typeof window.fetch === 'function' ? window.fetch.bind(window) : null);
        if (!container || !roomId || !send) return Promise.resolve();
        return send('/api/meet/rooms/' + encodeURIComponent(roomId) + '/messages', {
            cache: 'no-store', credentials: 'same-origin'
        }).then(function (response) {
            return response && response.ok ? response.json() : null;
        }).then(function (data) {
            if (!data || !Array.isArray(data.messages) || !container.isConnected) return;
            container.innerHTML = '';
            if (!data.messages.length) {
                addChatMessage('System', window.gbT ? window.gbT('meet-msg-empty', 'No messages yet') : 'No messages yet');
                return;
            }
            data.messages.forEach(function (message) {
                addChatMessage(message.sender_name || 'System', message.content || '');
            });
        }).catch(function () { /* chat history is optional */ });
    }

    window.joinRoom = async function(roomId, participantName) {
        const state = window._meetState;
        if (!roomId) return;
        var joining = {};
        state.joinAttempt = joining;
        state.roomId = roomId;
        function active() {
            return window._meetState === state && state.joinAttempt === joining && state.roomId === roomId;
        }
        state.participantId = generateId();
        state.participantName = participantName || 'Anonymous';

        var servers = await fetchIceServers(roomId);
        if (!active()) return;
        state.iceServers = servers;

        var handed = state.handoffStream;
        state.handoffStream = null;
        if (handed) {
            state.localStream = handed;
        } else if (state.limitedMedia) {
            state.localStream = null;
        } else {
            var chosen = state.devicePrefs || {};
            var constraints = {
                audio: chosen.audioId ? { deviceId: { exact: chosen.audioId } } : true,
                video: chosen.videoId ? { deviceId: { exact: chosen.videoId } } : true
            };
            try {
                var stream = await navigator.mediaDevices.getUserMedia(constraints);
                if (!active()) {
                    stream.getTracks().forEach(function(track) { track.stop(); });
                    return;
                }
                state.localStream = stream;
            } catch (err) {
                if (!active()) return;
                state.localStream = null;
                var statusNode = document.getElementById('connection-status');
                if (statusNode && window.gbT) {
                    statusNode.textContent = window.gbT('meet-device-limited-joined',
                        'Joined with limited audio and video');
                }
            }
        }
        if (state.localStream) {
            state.localStream.getAudioTracks().forEach(function(track) { if (state.isMuted) track.enabled = false; });
            state.localStream.getVideoTracks().forEach(function(track) { if (state.isCameraOff) track.enabled = false; });
            var localVideo = document.getElementById('local-video');
            if (localVideo) localVideo.srcObject = state.localStream;
        }

        await loadChatHistory(roomId);
        if (!active()) return;
        var protocol = window.location.protocol === 'https:' ? 'wss:' : 'ws:';
        /* #3622 — the meet signaling socket is same-origin, so the browser
         * sends the HttpOnly `gb-access-token` cookie on the upgrade. The
         * server binds the connection to that verified user; never put the
         * session token in the URL. */
        var wsUrl = protocol + '//' + window.location.host + '/ws/meet/' + encodeURIComponent(roomId);

        var socket = new WebSocket(wsUrl);
        state.signalingSocket = socket;

        socket.onopen = function() {
            if (!active() || state.signalingSocket !== socket) { socket.close(); return; }
            var statusEl = document.getElementById('connection-status');
            if (statusEl) statusEl.textContent = window.gbT ? window.gbT('meet-connected', 'Connected') : 'Connected';
            sendSignal({
                type: 'join',
                room_id: roomId,
                participant_id: state.participantId,
                participant_name: state.participantName
            });
        };

        const roster = new Map();
        function showRoster() {
            const list = document.getElementById("participants-list");
            if (!list) return;
            const names = [state.participantName, ...roster.values()];
            list.replaceChildren(...names.map(function(name) {
                const row = document.createElement("div");
                row.className = "participant-item";
                row.textContent = name;
                return row;
            }));
            const badge = document.getElementById("participant-count");
            if (badge) badge.textContent = String(names.length);
        }
        socket.onmessage = function(event) {
            if (!active() || state.signalingSocket !== socket) return;
            var msg;
            try {
                msg = JSON.parse(event.data);
            } catch (e) {
                return;
            }

            switch (msg.type) {
                case 'participant_list':
                    roster.clear();
                    (msg.participants || []).forEach(p => roster.set(p.id, p.name));
                    showRoster();
                    break;
                case 'user_joined':
                    roster.set(msg.participant_id, msg.participant_name);
                    showRoster();
                    createOffer(msg.participant_id);
                    addChatMessage('System', msg.participant_name + ' joined the meeting');
                    break;
                case 'offer':
                    handleOffer(msg.from_id, '', msg.sdp);
                    break;
                case 'answer':
                    handleAnswer(msg.from_id, msg.sdp);
                    break;
                case 'ice_candidate':
                    handleIceCandidate(msg.from_id, msg.candidate);
                    break;
                case 'user_left':
                    removeRemoteVideo(msg.participant_id);
                    roster.delete(msg.participant_id);
                    showRoster();
                    addChatMessage('System', 'Participant left the meeting');
                    break;
                case 'chat_message':
                    addChatMessage(msg.from_name, msg.content);
                    break;
                case 'screen_share_start':
                    addChatMessage('System', msg.participant_id + ' is sharing their screen');
                    break;
                case 'screen_share_stop':
                    addChatMessage('System', 'Screen sharing stopped');
                    break;
                case 'raise_hand':
                    addChatMessage('System', msg.participant_id + ' raised their hand');
                    break;
                case 'reaction':
                    showFloatingReaction(msg.emoji);
                    break;
                case 'error':
                    console.error('Signaling error:', msg.message);
                    break;
            }
        };

        socket.onclose = function() {
            if (!active() || state.signalingSocket !== socket) return;
            var statusEl = document.getElementById('connection-status');
            if (statusEl) statusEl.textContent = window.gbT ? window.gbT('meet-disconnected', 'Disconnected') : 'Disconnected';
            gbLog.debug('Signaling socket closed');
        };

        socket.onerror = function(err) {
            if (!active() || state.signalingSocket !== socket) return;
            console.error('Signaling socket error:', err);
        };
    };

    window.leaveRoom = function() {
        var state = window._meetState;

        M.stopVideoTest?.();
        state.joinAttempt = null;
        state.joining = false;
        state.iceServers = [];
        if (state.handoffStream) {
            state.handoffStream.getTracks().forEach(function(track) { track.stop(); });
            state.handoffStream = null;
        }
        try { sendSignal({ type: 'leave' }); } catch (e) { /* continue releasing devices */ }

        if (state.signalingSocket) {
            state.signalingSocket.close();
            state.signalingSocket = null;
        }

        Object.keys(state.peerConnections).forEach(function(id) {
            state.peerConnections[id].close();
        });
        state.peerConnections = {};

        if (state.localStream) {
            state.localStream.getTracks().forEach(function(track) { track.stop(); });
            state.localStream = null;
        }
        var localTile = document.getElementById('local-video');
        if (localTile) localTile.srcObject = null;
        state.limitedMedia = false;

        if (state.screenStream) {
            state.screenStream.getTracks().forEach(function(track) { track.stop(); });
            state.screenStream = null;
        }

        state.shareRequest = null;
        state.isScreenSharing = false;
        M.resetShareButton?.();
        if (window.GBInputMode?.isActive?.("meet-share")) {
            window.GBInputMode.exit("meet-share", { reason: "internal" });
        }
        var grid = document.getElementById('video-grid');
        if (grid) {
            var remoteTiles = grid.querySelectorAll('.remote-video');
            remoteTiles.forEach(function(tile) { tile.remove(); });
        }

        stopTimer();
    };

    window.enterMeeting = function() {
        var meetMain = document.querySelector('.meet-main');
        var meetHeader = document.querySelector('.meet-header');
        var meetingRoom = document.getElementById('meeting-room');
        if (meetMain) meetMain.classList.add('hidden');
        if (meetHeader) meetHeader.classList.add('hidden');
        if (meetingRoom) meetingRoom.classList.remove('hidden');
        var codeEl = document.getElementById('meeting-code');
        var nameEl = document.getElementById('user-name');
        var roomId = (window._meetState && window._meetState.pendingRoomId) ||
            (codeEl && codeEl.value ? codeEl.value.trim() : '') ||
            (window._meetState && window._meetState.roomId) || '';
        var participant = (nameEl && nameEl.value ? nameEl.value.trim() : '') || 'Guest';
        var hidden = document.getElementById('room-id-input');
        if (hidden && roomId) hidden.value = roomId;
        // #3377 — keep the embedded Minutes panel bound to the meeting room.
        if (window.loadMeetMinutes) window.loadMeetMinutes();
        var label = document.getElementById('room-id');
        if (label && roomId) label.textContent = window.gbT ? window.gbT('meet-room-label', 'Room: { $name }', { name: roomId }) : 'Room: ' + roomId;
        var socket = window._meetState.signalingSocket;
        var socketDead = !socket || socket.readyState > 1;
        if (roomId && !window._meetState.joining && socketDead &&
            typeof window.joinRoom === 'function') {
            window._meetState.joining = true;
            var pending = window.joinRoom(roomId, participant);
            var attempt = window._meetState.joinAttempt;
            Promise.resolve(pending).finally(function () {
                if (window._meetState.joinAttempt === attempt) window._meetState.joining = false;
            });
        }
        startTimer();
    };

    document.body.addEventListener('gb-meet-joined', function (event) {
        var detail = (event && event.detail) || {};
        if (!detail.room_id) return;
        window._meetState.pendingRoomId = detail.room_id;
        window.enterMeeting();
    });

    window.leaveMeeting = function() {
        window.leaveRoom();
        var roomInput = document.getElementById("room-id-input");
        if (roomInput) roomInput.value = "";
        if (window.clearMeetingInvite) window.clearMeetingInvite();
        window._meetState.pendingRoomId = null;
        window._meetState.roomId = null;
        var meetingRoom = document.getElementById('meeting-room');
        var meetMain = document.querySelector('.meet-main');
        var meetHeader = document.querySelector('.meet-header');
        if (meetingRoom) meetingRoom.classList.add('hidden');
        if (meetMain) meetMain.classList.remove('hidden');
        if (meetHeader) meetHeader.classList.remove('hidden');
    };

    function releaseRoom() {
        var state = window._meetState;
        if (!state) return;
        M.stopVideoTest?.();
        window.MeetDeviceCheck?.stop?.();
        if (state.roomId || state.joinAttempt || state.handoffStream || state.localStream || state.screenStream) {
            window.leaveMeeting();
        }
    }
    if (M.releaseRoom) {
        window.removeEventListener("gb:auth:logout", M.releaseRoom);
        window.removeEventListener("gb:session:cleared", M.releaseRoom);
        window.removeEventListener("pagehide", M.releaseRoom);
    }
    M.releaseRoom = releaseRoom;
    window.addEventListener("gb:auth:logout", releaseRoom);
    window.addEventListener("gb:session:cleared", releaseRoom);
    window.addEventListener("pagehide", releaseRoom);
    window.GBAppLifecycle?.onCleanup?.("meet", releaseRoom);
})();
