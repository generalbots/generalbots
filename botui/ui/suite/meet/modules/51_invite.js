"use strict";

// #3351 — the participants dialog invites through the room-scoped invite API
// (`/api/meet/conversations/:id/invites`) instead of the old stub endpoint.
// It creates a persisted, expiring token, lists pending invites, revokes them
// and closes only on 2xx; a failure stays in the dialog with the server reason.
(function () {
    var MEET_ROOMS_API = '/api/meet/conversations';

    function meetT(key, fallback, params) {
        return window.gbT ? window.gbT(key, fallback, params) : fallback;
    }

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

    window.meetInviteToast = meetToast;

    function joinLink(roomId) {
        return location.origin + '/meet?room=' + encodeURIComponent(roomId);
    }

    function inviteErrorText(data) {
        var key = data && data.message_key;
        if (key && typeof window.gbT === 'function') {
            var translated = window.gbT(key, '');
            if (translated) return translated;
        }
        return (data && (data.error || data.error_code)) ||
            meetT('meet-invite-failed', 'Could not create the invite');
    }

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

    function copyText(text) {
        if (!text) return Promise.resolve(false);
        if (navigator.clipboard && typeof navigator.clipboard.writeText === 'function') {
            return navigator.clipboard.writeText(text).then(function () { return true; })
                .catch(function () { return legacyCopy(text); });
        }
        return Promise.resolve(legacyCopy(text));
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
        var field = document.getElementById('invite-link') ||
            document.getElementById('meet-last-invite-link');
        copyText(field ? field.value : '').then(function (ok) {
            meetToast(meetT('meet-invite-copied', 'Invite link copied'),
                ok ? '' : meetT('meet-copy-meeting-link', 'Copy meeting link'), 'success');
        });
    };

    // An invite is pending only while it can still be redeemed. Revoked,
    // expired and fully-used tokens stay in the store for audit but must not
    // be presented as a usable "pending" invite (#3351).
    function inviteIsPending(invite, now) {
        if (!invite || invite.revoked_at) return false;
        var at = now == null ? Date.now() : now;
        if (invite.expires_at && Date.parse(invite.expires_at) <= at) return false;
        if (invite.max_uses != null && Number(invite.uses || 0) >= Number(invite.max_uses)) {
            return false;
        }
        return true;
    }

    window.meetInvitePending = inviteIsPending;

    function renderInvites(roomId, invites) {
        var list = document.getElementById('invite-list');
        if (!list) return;
        var rows = Array.isArray(invites) ? invites.filter(function (invite) {
            return inviteIsPending(invite);
        }) : [];
        if (!rows.length) {
            list.innerHTML = '<p class="meet-invite-empty">' +
                esc(meetT('meet-invite-none', 'No pending invites')) + '</p>';
            return;
        }
        list.innerHTML = '<strong>' + esc(meetT('meet-invite-list', 'Pending invites')) + '</strong>' +
            rows.map(function (invite) {
                var uses = (invite.uses || 0) + '/' +
                    (invite.max_uses == null ? '\u221E' : invite.max_uses);
                var expires = invite.expires_at
                    ? new Date(invite.expires_at).toLocaleString()
                    : '\u2014';
                return '<div class="meet-invite-row" data-invite-id="' + esc(invite.id) + '">' +
                    '<span>' + esc(invite.role) + ' \u00B7 ' + esc(uses) + ' \u00B7 ' +
                    esc(expires) + '</span>' +
                    '<button type="button" class="btn-secondary" data-revoke="' +
                    esc(invite.id) + '">' + esc(meetT('meet-invite-revoke', 'Revoke')) +
                    '</button></div>';
            }).join('');
        list.querySelectorAll('button[data-revoke]').forEach(function (button) {
            button.addEventListener('click', function () {
                button.disabled = true;
                inviteApi('/' + encodeURIComponent(roomId) + '/invites/' +
                    encodeURIComponent(button.getAttribute('data-revoke')), { method: 'DELETE' })
                    .then(function () {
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
                // A room that never had an invite has no conversation space
                // yet; 403 is the role matrix refusing a plain member.
                if (error.status === 403 || error.status === 404) {
                    list.innerHTML = '<p class="meet-invite-empty">' +
                        esc(meetT('meet-invite-none', 'No pending invites')) + '</p>';
                    return;
                }
                setInviteStatus(error.message, true);
            });
    }

    window.copyMeetingLink = function () {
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

    window.prepareInviteModal = function () {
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

    window.sendMeetingInvite = function () {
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
            window.history.replaceState({}, document.title,
                url.pathname + url.search + url.hash);
        } catch (err) {
            void err;
        }
    }

    // A copied link must open the meeting. `?invite=` is redeemed through the
    // same persisted token `accept_invite` checks; `?room=` enters directly.
    window.redeemMeetInvite = function () {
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
                meetToast(meetT('meet-invite-accepted', 'Invite accepted'),
                    accepted.name || '', 'success');
            }).catch(function (error) {
                meetToast(meetT('meet-invite-invalid',
                    'This invite link is not valid or has expired'), error.message, 'error');
            });
        }
        if (roomId) {
            window._meetState.pendingRoomId = roomId;
            if (typeof window.enterMeeting === 'function') window.enterMeeting();
        }
        return Promise.resolve(null);
    };
})();
