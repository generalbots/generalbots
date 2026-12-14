    window.openIntegrationsWindow = function () {
        var params = { tab: 'sources' };
        if (window.WindowManager && typeof window.WindowManager.openDeepLink === 'function') {
            window.WindowManager.openDeepLink('integrations', params);
        } else if (window.openDeepLink) {
            window.openDeepLink('integrations', params);
        } else {
            var w = window.open('/suite/desktop.html?app=integrations', '_blank', 'noopener,noreferrer'); if (w) { try { w.opener = null; } catch (e) { window.gbLogError ? gbLogError(e, "openIntegrationsWindow") : console.error("openIntegrationsWindow", e); } }
        }
        return false;
    };

    window.openAboutWindow = function () {
        if (window.WindowManager && typeof window.WindowManager.openDeepLink === 'function') {
            window.WindowManager.openDeepLink('about', {});
        } else if (window.openDeepLink) {
            window.openDeepLink('about', {});
        } else {
            var w = window.open('/suite/desktop.html?app=about', '_blank', 'noopener,noreferrer'); if (w) { try { w.opener = null; } catch (e) { window.gbLogError ? gbLogError(e, "openAboutWindow") : console.error("openAboutWindow", e); } }
        }
        return false;
    };

    window.__gbDirectoryIssuer = null;
    (function () {
        var token = "";
        try {
            token = localStorage.getItem("gb-access-token") ||
                sessionStorage.getItem("gb-access-token") ||
                localStorage.getItem("management_token") ||
                "";
        } catch (e) { token = ""; }
        var headers = token ? { Authorization: "Bearer " + token } : {};
        fetch('/api/auth/directory-config', { headers: headers, cache: 'no-store' })
            .then(function (r) { return r.ok ? r.json() : null; })
            .then(function (cfg) {
                if (cfg && cfg.issuer_url) {
                    window.__gbDirectoryIssuer = String(cfg.issuer_url).replace(/\/$/, '');
                }
            })
            .catch(function () {   });
    })();
    window.openZitadelConsole = function () {
        var target = window.__gbDirectoryIssuer
            ? window.__gbDirectoryIssuer + (window.__gbDirectoryIssuer.indexOf('/ui') === -1 ? '/ui/console' : '')
            : null;
        if (target) {
            var w = window.open(target, '_blank', 'noopener,noreferrer'); if (w) { try { w.opener = null; } catch (e) { window.gbLogError ? gbLogError(e, "openZitadelConsole") : console.error("openZitadelConsole", e); } }
        } else {
            if (typeof showToast === 'function') {
                showToast('Directory address unavailable', 'error');
            }
            console.warn('openZitadelConsole: no directory issuer configured');
        }
        return false;
    };

    function showSection(sectionId, element) {
        var targetSection = document.getElementById(sectionId + '-section');
        // #3363 — a nav entry that opens a window (About) has no section; do
        // not throw or blank the panel when a caller still invokes this.
        if (!targetSection) return false;
        document.querySelectorAll('.settings-section').forEach(section => {
            section.classList.remove('active');
        });

        targetSection.classList.add('active');

        document.querySelectorAll('.nav-item').forEach(item => {
            item.classList.remove('active');
        });
        element.classList.add('active');

        // #3363 — settings-nav.js already closes the drawer from its capture
        // listener and moves focus to the section heading. Toggling here ran
        // after that and reopened the drawer, covering the panel the user had
        // just chosen. On compact layouts ask the owner module to close.
        if (window.innerWidth <= 768) {
            if (window.GBSettingsDrawer) window.GBSettingsDrawer.close(false);
            else toggleSettingsSidebar();
        }

        return false;
    }

    function toggleSettingsSidebar() {
        // #3363 — one drawer implementation: settings-nav.js owns aria state,
        // focus return, Escape and the compact breakpoint.
        if (window.GBSettingsDrawer) {
            window.GBSettingsDrawer.toggle();
            return;
        }
        const sidebar = document.querySelector('.settings-sidebar');
        const overlay = document.getElementById('sidebar-overlay');
        sidebar.classList.toggle('open');
        overlay.classList.toggle('show');
    }

    window.clearLocalCache = function () {
        function clear() {
            try {
                Object.keys(localStorage)
                    .filter(function (k) { return k.indexOf('gb_') === 0 || k.indexOf('gb-') === 0; })
                    .forEach(function (k) { localStorage.removeItem(k); });
                showToast('Local cache cleared');
            } catch (e) {
                showToast('Could not clear the cache', 'error');
            }
        }
        if (window.WindowManager && typeof window.WindowManager.confirmFloating === 'function') {
            window.WindowManager.confirmFloating(
                'Clear local cache',
                'Remove cached settings and drafts from this browser profile?',
                clear
            );
            return;
        }
        clear();
    };

    function tr(key, fallback, params) {
        return typeof window.gbT === 'function' ? window.gbT(key, fallback, params) : fallback;
    }

    window.gbSettingsPasswordResult = function (event) {
        var detail = event && event.detail ? event.detail : {};
        var xhr = detail.xhr;
        var form = detail.elt;
        if (!xhr) return;
        var ok = xhr.status >= 200 && xhr.status < 300;
        if (ok) {
            if (form && typeof form.reset === 'function') form.reset();
            var count = parseInt(xhr.getResponseHeader('X-Mailboxes-Updated') || '0', 10);
            if (!isFinite(count) || count < 0) count = 0;
            var message = count > 0
                ? tr('settings-password-changed-mailboxes',
                    'Password updated for login and ' + count + ' mailbox(es).',
                    { count: count })
                : tr('settings-password-changed',
                    'Password changed. Use the new password next time you sign in.');
            showToast(message);
            return;
        }
        var text = (xhr.responseText || '').trim();
        if (text) {
            showToast(text, 'error');
        } else {
            showToast(tr('settings-password-error-generic',
                'Could not change the password. Try again.'), 'error');
        }
    };

    function showToast(message, type = 'success') {
        if (window.showNotification) {
            window.showNotification(message, type);
        } else {
            const toast = document.createElement('div');
            toast.className = 'toast-notification toast-' + type;
            const isError = type === 'error' || type === 'danger';
            toast.setAttribute('role', isError ? 'alert' : 'status');
            toast.setAttribute('aria-live', isError ? 'assertive' : 'polite');
            toast.setAttribute('aria-atomic', 'true');
            toast.textContent = message;
            toast.style.cssText = 'position:fixed;top:20px;right:20px;padding:12px 24px;background:var(--id-ink);color:var(--id-surface-solid);border-radius: var(--id-radius-sm);z-index:var(--z-system);animation:fadeIn 0.3s';
            document.body.appendChild(toast);
            setTimeout(() => toast.remove(), 3000);
        }
    }

    function persistPref(key, value) {
        try {
            localStorage.setItem(key, String(value));
        } catch (e) { window.gbLogError ? gbLogError(e, "persistPref") : console.error("persistPref", e); }
    }

    var PREFERENCE_KEYS = {
        compact_mode: 'gb-compact-mode',
        show_sidebar: 'gb-show-sidebar',
        animations: 'gb-animations',
        push_enabled: 'gb-push-enabled',
        push_sound: 'gb-push-sound',
        desktop_notifications: 'gb-desktop-notifications',
        badge_count: 'gb-badge-count'
    };

    function applyPreferenceToggles() {
        Object.keys(PREFERENCE_KEYS).forEach(function (name) {
            var input = document.querySelector('[name="' + name + '"]');
            if (!input) return;
            var saved = localStorage.getItem(PREFERENCE_KEYS[name]);
            if (saved === null) return;
            input.checked = saved === 'true';
        });
        document.body.classList.toggle('compact-mode', localStorage.getItem('gb-compact-mode') === 'true');
        document.body.classList.toggle('no-animations', localStorage.getItem('gb-animations') === 'false');
        document.body.classList.toggle('sidebar-hidden', localStorage.getItem('gb-show-sidebar') === 'false');
    }

    var TIMEZONE_FALLBACKS = [
        'America/Sao_Paulo', 'America/New_York', 'America/Chicago',
        'America/Denver', 'America/Los_Angeles', 'Europe/London',
        'Europe/Paris', 'Europe/Berlin', 'Asia/Tokyo', 'Asia/Shanghai',
        'Australia/Sydney', 'UTC'
    ];

    function timezoneList() {
        try {
            if (typeof Intl.supportedValuesOf === 'function') {
                var zones = Intl.supportedValuesOf('timeZone');
                if (Array.isArray(zones) && zones.length) return zones;
            }
        } catch (e) {   }
        return TIMEZONE_FALLBACKS;
    }

    function fillTimezoneSelect() {
        var select = document.getElementById('timezone-select');
        if (!select || select.getAttribute('data-filled') === '1') return;
        var saved = localStorage.getItem('gb-timezone') || 'UTC';
        var zones = timezoneList();
        if (zones.indexOf(saved) === -1) zones = zones.concat([saved]);
        select.innerHTML = zones.map(function (zone) {
            return '<option value="' + zone + '">' + zone + '</option>';
        }).join('');
        select.value = saved;
        select.setAttribute('data-filled', '1');
    }

    function syncProfileTimezone() {
        var hidden = document.getElementById('profile-timezone');
        if (!hidden) return;
        var saved = localStorage.getItem('gb-timezone');
        if (saved) hidden.value = saved;
    }

    function restoreLocaleSelects() {
        fillTimezoneSelect();
        var selects = {
            'date-format-select': 'gb-date-format',
            'time-format-select': 'gb-time-format',
            'timezone-select': 'gb-timezone',
            'first-day-select': 'gb-first-day'
        };
        Object.keys(selects).forEach(function (id) {
            var select = document.getElementById(id);
            var saved = localStorage.getItem(selects[id]);
            if (select && saved) select.value = saved;
        });
        syncProfileTimezone();
    }

    window.toggleCompactMode = function (checkbox) {
        persistPref('gb-compact-mode', checkbox.checked);
        document.body.classList.toggle('compact-mode', checkbox.checked);
        showToast(checkbox.checked ? 'Compact mode enabled' : 'Compact mode disabled');
        window.dispatchEvent(new CustomEvent('gb-compact-mode-changed', {
            detail: { compact: checkbox.checked },
        }));
    };
    window.addEventListener('gb-compact-mode-changed', function (e) {
        var enabled = !!(e && e.detail && e.detail.compact);
        var input = document.querySelector('[name="compact_mode"]');
        if (input) input.checked = enabled;
        document.body.classList.toggle('compact-mode', enabled);
    });

    window.toggleShowSidebar = function (checkbox) {
        persistPref('gb-show-sidebar', checkbox.checked);
        document.body.classList.toggle('sidebar-hidden', !checkbox.checked);
        showToast(checkbox.checked ? 'Sidebar shown' : 'Sidebar hidden');
        window.dispatchEvent(new CustomEvent('gb-sidebar-visibility-changed', {
            detail: { show: checkbox.checked },
        }));
    };

    window.addEventListener('gb-sidebar-visibility-changed', function (e) {
        var show = !!(e && e.detail && e.detail.show);
        var input = document.querySelector('[name="show_sidebar"]');
        if (input) input.checked = show;
    });

    window.toggleAnimations = function (checkbox) {
        persistPref('gb-animations', checkbox.checked);
        document.body.classList.toggle('no-animations', !checkbox.checked);
        showToast(checkbox.checked ? 'Animations enabled' : 'Animations disabled');
    };

    window.changeDateFormat = function (format) {
        persistPref('gb-date-format', format);
        showToast('Date format updated');
    };

    window.changeTimeFormat = function (format) {
        persistPref('gb-time-format', format);
        showToast('Time format updated');
    };

    window.changeTimezone = function (tz) {
        if (!tz) return;
        persistPref('gb-timezone', tz);
        syncProfileTimezone();
        showToast('Timezone updated');
    };

    window.changeFirstDay = function (day) {
        if (!day) return;
        persistPref('gb-first-day', day);
        showToast('First day of week updated');
    };

    window.togglePushNotifications = function (checkbox) {
        persistPref('gb-push-enabled', checkbox.checked);
        if (checkbox.checked && window.Notification && Notification.permission === 'default') {
            Notification.requestPermission();
        }
        showToast(checkbox.checked ? 'Push notifications enabled' : 'Push notifications disabled');
    };

    window.toggleDesktopNotifications = function (checkbox) {
        persistPref('gb-desktop-notifications', checkbox.checked);
        showToast(checkbox.checked ? 'Desktop notifications enabled' : 'Desktop notifications disabled');
    };

    window.gbDesktopNotificationsEnabled = function () {
        var stored = localStorage.getItem('gb-desktop-notifications');
        return stored === null || stored === 'true';
    };

    window.toggleBadgeCount = function (checkbox) {
        persistPref('gb-badge-count', checkbox.checked);
        if (!checkbox.checked) {
            try {
                var tauri = window.GBTAURI || window.__TAURI_INTERNALS__;
                if (tauri && tauri.invoke) {
                    tauri.invoke('set_badge_count', { count: 0 }).catch(function (err) {
                        console.debug("[gb-settings] Badge clear failed:", err);
                    });
                }
            } catch (e) {   }
        }
        showToast(checkbox.checked ? 'Badge count enabled' : 'Badge count disabled');
    };

    window.gbBadgeCountEnabled = function () {
        var stored = localStorage.getItem('gb-badge-count');
        return stored === null || stored === 'true';
    };

    window.gbSetBadgeCount = function (count) {
        if (!window.gbBadgeCountEnabled()) return;
        try {
            var tauri = window.GBTAURI || window.__TAURI_INTERNALS__;
            if (tauri && tauri.invoke) {
                tauri.invoke('set_badge_count', { count: count || 0 }).catch(function (err) {
                    console.debug("[gb-settings] Badge update failed:", err);
                });
            }
        } catch (e) {   }
    };

    window.openCloudBilling = function () {
        var base = window.GB_CLOUD_URL;
        if (!base) {
            base = (window.location.origin || '').replace(/:(3000|8080)$/, ':4000');
        }
        var w = window.open(base.replace(/\/$/, '') + '/cloud/billing', '_blank', 'noopener,noreferrer'); if (w) { try { w.opener = null; } catch (e) { window.gbLogError ? gbLogError(e, "openCloudBilling") : console.error("openCloudBilling", e); } }
        return false;
    };

    function bindDataPrefs() {
        var controls = document.querySelectorAll('[data-pref]');
        Array.prototype.forEach.call(controls, function (control) {
            var key = control.getAttribute('data-pref');
            var saved = localStorage.getItem(key);
            if (saved !== null) {
                if (control.type === 'checkbox') {
                    control.checked = saved === 'true';
                } else {
                    control.value = saved;
                }
            }
            control.addEventListener('change', function () {
                var value = control.type === 'checkbox' ? control.checked : control.value;
                persistPref(key, value);
                showToast('Preference saved');
            });
        });
    }

    function initPreferences() {
        applyPreferenceToggles();
        restoreLocaleSelects();
        bindDataPrefs();
    }

    window.gbSettingsRequestError = function (target, event) {
        if (!target || !event || !event.detail) return;
        var status = event.detail.xhr ? event.detail.xhr.status : 0;
        var message = status === 401
            ? 'Your session is not authorized for this request. Sign in again from the desktop and retry.'
            : 'Request failed' + (status ? ' (HTTP ' + status + ')' : '') + '. Please retry.';
        target.setAttribute('role', 'alert');
        target.setAttribute('aria-live', 'assertive');
        target.setAttribute('aria-atomic', 'true');
        target.innerHTML = '<div class="error-state"><p>' + message + '</p></div>';
    };
    if (!window.__gbSettingsRequestErrorBound) {
        window.__gbSettingsRequestErrorBound = true;
        document.addEventListener('htmx:responseError', function (event) {
            var path = event.detail && event.detail.pathInfo
                ? event.detail.pathInfo.requestPath
                : '';
            if (!/^\/api\/(user|admin)\//.test(path)) return;
            // The password form reports its own 400 text and must keep its
            // inputs; the generic handler would replace the form with a bare
            // "Request failed (HTTP 400)" panel.
            if (path === "/api/user/password") return;
            var target = event.detail && event.detail.target;
            if (target) window.gbSettingsRequestError(target, event);
        });
    }

    if (document.readyState === 'loading') {
        document.addEventListener('DOMContentLoaded', initPreferences);
    } else {
        initPreferences();
    }
    document.addEventListener('htmx:afterSwap', function () {
        fillTimezoneSelect();
        syncProfileTimezone();
    });
