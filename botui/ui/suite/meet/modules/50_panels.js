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
        var panels = ['participants', 'chat', 'transcription', 'minutes'];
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

    var MEET_ROOMS_API = '/api/meet/conversations';

    function esc(value) {
        return String(value == null ? '' : value)
            .replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;')
            .replace(/"/g, '&quot;').replace(/'/g, '&#39;');
    }

    function meetToast(title, message, kind) {
        if (window.GBToasts && typeof window.GBToasts.show === 'function') {
            window.GBToasts.show(title, message || '', kind || 'info');
        } else if (typeof window.toast === 'function') {
            window.toast(message || title, kind || 'info');
        } else {
            gbLog.debug('Notification:', title, message);
        }
    }

    function joinLink(roomId) {
        return location.origin + '/meet?room=' + encodeURIComponent(roomId);
    }

    function inviteErrorText(data) {
        var key = data && data.message_key;
        if (key && typeof window.gbT === 'function') {
            var translated = window.gbT(key, '');
            if (translated) return translated;
        }
        return (data && (data.error || data.error_code)) || meetT('meet-invite-failed', 'Could not create the invite');
    }

    // One API surface for the dialog: the room-scoped invite routes that
    // `accept_invite` and the room admin panel already use (#3351).
    function inviteApi(path, options) {
        var opts = options || {};
        var request = (window.GBSession && typeof window.GBSession.fetch === 'function')
            ? window.GBSession.fetch
            : function (url, init) { return fetch(url, init); };
        return request(MEET_ROOMS_API + path, {
            method: opts.method || 'GET',
            credentials: 'same-origin',
            headers: { Accept: 'application/json', 'Content-Type': 'application/json' },
            body: opts.body === undefined ? undefined : JSON.stringify(opts.body)
        }).then(function (response) {
            return response.json().catch(function () { return {}; }).then(function (data) {
                if (!response.ok) {
                    var error = new Error(inviteErrorText(data));
                    error.status = response.status;
                    error.code = data && data.error_code;
                    throw error;
                }
                return data;
            });
        });
    }

    function copyText(text) {
        if (!text) return Promise.resolve(false);
        if (navigator.clipboard && typeof navigator.clipboard.writeText === 'function') {
            return navigator.clipboard.writeText(text).then(function () { return true; })
                .catch(function () { return legacyCopy(text); });
        }
        return Promise.resolve(legacyCopy(text));
    }

    function legacyCopy(text) {
        try {
            var field = document.createElement('textarea');
            field.value = text;
            field.setAttribute('readonly', 'readonly');
            field.style.position = 'fixed';
            field.style.opacity = '0';
            document.body.appendChild(field);
            field.select();
            var copied = document.execCommand('copy');
            field.remove();
            return copied;
        } catch (err) {
            return false;
        }
    }

    function setInviteStatus(message, isError) {
        var status = document.getElementById('invite-status');
        if (!status) return;
        status.textContent = message || '';
        status.classList.toggle('is-error', !!isError);
    }

    function ensureInviteFields() {
        var form = document.querySelector('#invite-modal form.modal-body');
        if (!form || document.getElementById('invite-policy')) return;
        var actions = form.querySelector('.modal-actions');
        var policy = document.createElement('div');
        policy.id = 'invite-policy';
        policy.innerHTML =
            '<div class="form-group">' +
            '<label for="invite-role">' + esc(meetT('meet-invite-role', 'Role')) + '</label>' +
            '<select id="invite-role">' +
            '<option value="member">' + esc(meetT('meet-msg-role-member', 'Member')) + '</option>' +
            '<option value="guest">' + esc(meetT('meet-msg-role-guest', 'Guest')) + '</option>' +
            '</select>' +
            '<label for="invite-expiry">' + esc(meetT('meet-invite-expiry', 'Expires in (hours)')) + '</label>' +
            '<input id="invite-expiry" type="number" min="1" max="720" value="168" />' +
            '<label for="invite-max-uses">' + esc(meetT('meet-invite-uses', 'Maximum uses')) + '</label>' +
            '<input id="invite-max-uses" type="number" min="1" max="1000" value="10" />' +
            '</div>';
        var status = document.createElement('p');
        status.id = 'invite-status';
        status.className = 'meet-invite-status';
        status.setAttribute('role', 'status');
        status.setAttribute('aria-live', 'polite');
        var created = document.createElement('div');
        created.id = 'invite-result';
        created.className = 'meet-invite-created';
        created.hidden = true;
        var list = document.createElement('div');
        list.id = 'invite-list';
        list.className = 'meet-invite-list';
        if (actions && actions.parentNode) {
            actions.parentNode.insertBefore(policy, actions);
            actions.parentNode.insertBefore(created, actions);
            actions.parentNode.insertBefore(list, actions);
            actions.parentNode.insertBefore(status, actions);
        } else {
            form.appendChild(policy);
            form.appendChild(created);
            form.appendChild(list);
            form.appendChild(status);
        }
        var submit = form.querySelector('button[type="submit"]');
        if (submit) {
            submit.removeAttribute('data-i18n');
            submit.textContent = meetT('meet-invite-create', 'Create invite link');
        }
    }

    function showCreatedInvite(link) {
        var result = document.getElementById('invite-result');
        if (result) {
            result.hidden = false;
            result.innerHTML = '<label>' + esc(meetT('meet-invite-link', 'Invite link')) + '</label>' +
                '<div class="copy-input"><input type="text" id="invite-link" readonly value="' + esc(link) + '" />' +
                '<button type="button" class="btn-icon" onclick="copyInviteLink()" aria-label="' +
                esc(meetT('meet-copy-meeting-link', 'Copy meeting link')) + '">&#128203;</button></div>';
        }
        // Kept outside the dialog so the link is still visible after it closes.
        var actions = document.querySelector('#participants-panel .panel-actions');
        if (actions && actions.parentNode) {
            var box = document.getElementById('meet-last-invite');
            if (!box) {
                box = document.createElement('div');
                box.id = 'meet-last-invite';
                box.className = 'meet-last-invite';
                actions.parentNode.insertBefore(box, actions.nextSibling);
            }
            box.innerHTML = '<span>' + esc(meetT('meet-invite-link', 'Invite link')) + '</span>' +
                '<input type="text" id="meet-last-invite-link" readonly value="' + esc(link) + '" />' +
                '<button type="button" class="btn-icon" onclick="copyInviteLink()" aria-label="' +
                esc(meetT('meet-copy-meeting-link', 'Copy meeting link')) + '">&#128203;</button>';
        }
    }

    window.copyInviteLink = function () {
        var field = document.getElementById('invite-link') || document.getElementById('meet-last-invite-link');
        copyText(field ? field.value : '').then(function (ok) {
            meetToast(meetT('meet-invite-copied', 'Invite link copied'),
                ok ? '' : meetT('meet-copy-meeting-link', 'Copy meeting link'), 'success');
        });
    };

    function renderInvites(roomId, invites) {
        var list = document.getElementById('invite-list');
        if (!list) return;
        var rows = Array.isArray(invites) ? invites.filter(function (invite) {
            return !invite.revoked_at;
        }) : [];
        if (!rows.length) {
            list.innerHTML = '<p class="meet-invite-empty">' + esc(meetT('meet-invite-none', 'No pending invites')) + '</p>';
            return;
        }
        list.innerHTML = '<strong>' + esc(meetT('meet-invite-list', 'Pending invites')) + '</strong>' +
            rows.map(function (invite) {
                var uses = (invite.uses || 0) + '/' + (invite.max_uses == null ? '\u221E' : invite.max_uses);
                var expires = invite.expires_at ? new Date(invite.expires_at).toLocaleString() : '\u2014';
                return '<div class="meet-invite-row" data-invite-id="' + esc(invite.id) + '">' +
                    '<span>' + esc(invite.role) + ' \u00B7 ' + esc(uses) + ' \u00B7 ' + esc(expires) + '</span>' +
                    '<button type="button" class="btn-secondary" data-revoke="' + esc(invite.id) + '">' +
                    esc(meetT('meet-invite-revoke', 'Revoke')) + '</button></div>';
            }).join('');
        list.querySelectorAll('button[data-revoke]').forEach(function (button) {
            button.addEventListener('click', function () {
                button.disabled = true;
                inviteApi('/' + encodeURIComponent(roomId) + '/invites/' + encodeURIComponent(button.getAttribute('data-revoke')), {
                    method: 'DELETE'
                }).then(function () {
                    meetToast(meetT('meet-invite-revoked', 'Invite revoked'), '', 'success');
                    return loadInvites(roomId);
                }).catch(function (error) {
                    button.disabled = false;
                    setInviteStatus(error.message, true);
                });
            });
        });
    }

    function loadInvites(roomId) {
        return inviteApi('/' + encodeURIComponent(roomId) + '/invites')
            .then(function (invites) { renderInvites(roomId, invites); })
            .catch(function (error) {
                var list = document.getElementById('invite-list');
                if (!list) return;
                list.innerHTML = '';
                if (error.status === 403 || error.status === 404) {
                    list.innerHTML = '<p class="meet-invite-empty">' + esc(meetT('meet-invite-none', 'No pending invites')) + '</p>';
                    return;
                }
                setInviteStatus(error.message, true);
            });
    }

    window.copyMeetingLink = function() {
        var input = document.getElementById('meeting-link');
        var room = document.getElementById('room-id-input');
        var link = (input && input.value) || (room && room.value ? joinLink(room.value) : '');
        if (!link) {
            setInviteStatus(meetT('meet-join-room-first', 'Join a room first'), true);
            return;
        }
        if (input && !input.value) input.value = link;
        copyText(link).then(function (ok) {
            meetToast(meetT('meet-copied-meeting-link', 'Meeting link copied'),
                ok ? '' : link, ok ? 'success' : 'warning');
        });
    };

    window.prepareInviteModal = function() {
        var input = document.getElementById('meeting-link');
        var room = document.getElementById('room-id-input');
        var roomId = room ? room.value : '';
        ensureInviteFields();
        setInviteStatus('');
        var result = document.getElementById('invite-result');
        if (result) { result.hidden = true; result.innerHTML = ''; }
        if (!roomId) {
            setInviteStatus(meetT('meet-join-room-first', 'Join a room first'), true);
            return;
        }
        if (input) input.value = joinLink(roomId);
        loadInvites(roomId);
    };

    window.sendMeetingInvite = function() {
        var room = document.getElementById('room-id-input');
        var roomId = room ? room.value : '';
        if (!roomId) {
            setInviteStatus(meetT('meet-join-room-first', 'Join a room first'), true);
            return;
        }
        var role = document.getElementById('invite-role');
        var expiry = document.getElementById('invite-expiry');
        var uses = document.getElementById('invite-max-uses');
        var hours = parseInt(expiry && expiry.value, 10);
        if (!hours || hours < 1) hours = 168;
        var maxUses = parseInt(uses && uses.value, 10);
        if (!maxUses || maxUses < 1) maxUses = 10;
        var submit = document.querySelector('#invite-modal button[type="submit"]');
        if (submit) submit.disabled = true;
        inviteApi('/' + encodeURIComponent(roomId) + '/invites', {
            method: 'POST',
            body: {
                invite_type: 'link',
                role: role ? role.value : 'member',
                expires_in_seconds: hours * 3600,
                max_uses: maxUses
            }
        }).then(function (invite) {
            var link = location.origin + '/meet?invite=' + encodeURIComponent(invite.token);
            showCreatedInvite(link);
            window.hideModal('invite-modal');
            meetToast(meetT('meet-invite-created', 'Invite created'), link, 'success');
            copyText(link);
            return loadInvites(roomId);
        }).catch(function (error) {
            setInviteStatus(error.message, true);
        }).then(function () {
            if (submit) submit.disabled = false;
        });
    };

    function queryParam(name) {
        try {
            return new URLSearchParams(window.location.search).get(name);
        } catch (err) {
            return null;
        }
    }

    function forgetQuery(name) {
        try {
            var url = new URL(window.location.href);
            url.searchParams.delete(name);
            window.history.replaceState({}, document.title, url.pathname + url.search + url.hash);
        } catch (err) {
            void err;
        }
    }

    // A copied link must open the meeting. `?invite=` is redeemed through the
    // same persisted token `accept_invite` checks; `?room=` enters directly.
    window.redeemMeetInvite = function() {
        var token = queryParam('invite');
        var roomId = queryParam('room');
        if (token) {
            return inviteApi('/invites/' + encodeURIComponent(token) + '/accept', {
                method: 'POST',
                body: {}
            }).then(function (accepted) {
                forgetQuery('invite');
                window._meetState.pendingRoomId = accepted.conversation_id;
                if (typeof window.enterMeeting === 'function') window.enterMeeting();
                meetToast(meetT('meet-invite-accepted', 'Invite accepted'), accepted.name || '', 'success');
            }).catch(function (error) {
                meetToast(meetT('meet-invite-invalid', 'This invite link is not valid or has expired'),
                    error.message, 'error');
            });
        }
        if (roomId) {
            window._meetState.pendingRoomId = roomId;
            if (typeof window.enterMeeting === 'function') window.enterMeeting();
        }
        return Promise.resolve(null);
    };

    window.testVideo = async function() {
        try {
            var stream = await navigator.mediaDevices.getUserMedia({ video: true });
            var preview = document.getElementById('preview-video');
            if (preview) preview.srcObject = stream;
        } catch (err) {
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
        meetToast(meetT('meet-notification', 'Notice'), message, 'info');
    };
})();
