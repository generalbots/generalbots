(function () {
    "use strict";
    var M = window.GBMeetInternal;
    var generateId = M.generateId, fetchIceServers = M.fetchIceServers;
    var sendSignal = M.sendSignal, addChatMessage = M.addChatMessage;
    var createOffer = M.createOffer, handleOffer = M.handleOffer;
    var handleAnswer = M.handleAnswer, handleIceCandidate = M.handleIceCandidate;
    var removeRemoteVideo = M.removeRemoteVideo, showFloatingReaction = M.showFloatingReaction;
    var startTimer = M.startTimer, stopTimer = M.stopTimer;

    window.joinRoom = async function(roomId, participantName) {
        const state = window._meetState;
        state.roomId = roomId;
        state.participantId = generateId();
        state.participantName = participantName || 'Anonymous';

        state.iceServers = await fetchIceServers();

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
                state.localStream = await navigator.mediaDevices.getUserMedia(constraints);
            } catch (err) {
                state.localStream = null;
                var statusNode = document.getElementById('connection-status');
                if (statusNode && window.gbT) {
                    statusNode.textContent = window.gbT('meet-device-limited-joined',
                        'Joined with limited audio and video');
                }
            }
        }
        if (state.localStream) {
            var localVideo = document.getElementById('local-video');
            if (localVideo) localVideo.srcObject = state.localStream;
        }

        var protocol = window.location.protocol === 'https:' ? 'wss:' : 'ws:';
        var wsUrl = protocol + '//' + window.location.host + '/ws/meet/' + encodeURIComponent(roomId);
        var meetToken = '';
        try {
            if (typeof window.getGBAccessToken === 'function') {
                meetToken = window.getGBAccessToken() || '';
            }
            if (!meetToken) {
                meetToken = window.localStorage.getItem('gb-access-token') ||
                    window.sessionStorage.getItem('gb-access-token') || '';
            }
        } catch (e) { meetToken = ''; }
        if (meetToken) wsUrl += '?token=' + encodeURIComponent(meetToken);

        state.signalingSocket = new WebSocket(wsUrl);

        state.signalingSocket.onopen = function() {
            var statusEl = document.getElementById('connection-status');
            if (statusEl) statusEl.textContent = window.gbT ? window.gbT('meet-connected', 'Connected') : 'Connected';
            sendSignal({
                type: 'join',
                room_id: roomId,
                participant_id: state.participantId,
                participant_name: state.participantName
            });
        };

        state.signalingSocket.onmessage = function(event) {
            var msg;
            try {
                msg = JSON.parse(event.data);
            } catch (e) {
                return;
            }

            switch (msg.type) {
                case 'user_joined':
                    createOffer(msg.participant_id);
                    break;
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

        state.signalingSocket.onclose = function() {
            var statusEl = document.getElementById('connection-status');
            if (statusEl) statusEl.textContent = window.gbT ? window.gbT('meet-disconnected', 'Disconnected') : 'Disconnected';
            gbLog.debug('Signaling socket closed');
        };

        state.signalingSocket.onerror = function(err) {
            console.error('Signaling socket error:', err);
        };
    };

    window.leaveRoom = function() {
        var state = window._meetState;

        sendSignal({ type: 'leave' });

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
            Promise.resolve(window.joinRoom(roomId, participant)).finally(function () {
                window._meetState.joining = false;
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
})();
