"use strict";

/* #4766 — honest load/error state copy and localized confirmation text for the
 * Plugins app. Kept outside the workflow module so the workflow stays small;
 * all user-facing text goes through gbT keys with English fallbacks. */
(function (window) {
    window.GBPluginState = function (t) {
        function loadState() {
            var list = document.getElementById('plugin-list');
            return list ? (list.getAttribute('data-load-state') || '') : '';
        }

        function loadStatus(state) {
            if (state === 'forbidden') return 403;
            if (state === 'rate-limited') return 429;
            if (state === 'unsupported') return 404;
            return 500;
        }

        function loadErrorCopy(status) {
            if (status === 401 || status === 403) {
                return { state: 'forbidden',
                    title: t('plugins-load-forbidden-title', 'Administrator permission is required'),
                    desc: t('plugins-load-forbidden-desc', 'You do not have permission to manage plugins. Sign in with an administrator account.') };
            }
            if (status === 429) {
                return { state: 'rate-limited',
                    title: t('plugins-load-rate-limited-title', 'Too many requests'),
                    desc: t('plugins-load-rate-limited-desc', 'The server is rate limiting requests. Wait a moment and try again.') };
            }
            if (status === 404 || status === 501) {
                return { state: 'unsupported',
                    title: t('plugins-title', 'Plugin Manager'),
                    desc: t('plugins-unsupported-upload', 'This service does not support plugin installation. No file was accepted.') };
            }
            return { state: 'failed',
                title: t('plugins-load-failed-title', 'Could not load plugins'),
                desc: t('plugins-load-failed-desc', 'Plugins could not be loaded right now. Try again.') };
        }

        function blockedTitle(supportMissing, state, missing) {
            if (supportMissing) return t('plugins-unsupported-upload',
                'This service does not support plugin installation. No file was accepted.');
            if (state === 'forbidden') return t('plugins-load-forbidden-title', 'Administrator permission is required');
            if (state === 'rate-limited') return t('plugins-load-rate-limited-title', 'Too many requests');
            if (state === 'failed') return t('plugins-load-failed-title', 'Could not load plugins');
            if (missing) return t('plugins-signing-missing-title', 'Plugin signing is not configured');
            return '';
        }

        function setStatus(message, level) {
            var preview = document.getElementById('plugin-preview');
            var status = preview && !preview.hidden ? document.getElementById('plugin-preview-status') : document.getElementById('plugins-status');
            if (!status) return;
            status.textContent = '';
            if (!message) return;
            var notice = document.createElement('div');
            notice.className = 'alert alert-' + (level || 'warning');
            notice.setAttribute('role', level === 'error' ? 'alert' : 'status');
            notice.textContent = message;
            status.appendChild(notice);
        }

        function esc(value) {
            return String(value == null ? '' : value)
                .replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;')
                .replace(/"/g, '&quot;').replace(/'/g, '&#39;');
        }

        function detailRow(key, fallback, value) {
            return '<div><dt>' + esc(t(key, fallback)) + '</dt><dd>' + esc(value || '—') + '</dd></div>';
        }

        function capabilityList(value) {
            var items = String(value || '').split(',').filter(function (item) {
                return item.trim() !== '';
            });
            if (!items.length) return '—';
            return items.map(function (item) { return '<span class="meta-item">' + esc(item.trim()) + '</span>'; }).join(' ');
        }

        function invalidFunction() {
            return t('plugins-invalid-functions',
                'Functions must include valid names, methods, paths, and parameter lists.');
        }

        function validFunction(value) {
            if (!value || typeof value !== 'object' || Array.isArray(value)) return false;
            var name = typeof value.name === 'string' ? value.name.trim() : '';
            var method = typeof value.method === 'string' ? value.method.trim().toUpperCase() : '';
            var path = typeof value.path === 'string' ? value.path : '';
            var methods = { GET: true, POST: true, PUT: true, PATCH: true, DELETE: true };
            if (!name || !method || !methods[method] || !path || path.trim() !== path ||
                /[\u0000-\u0020\u007f]/.test(path) || path.charAt(0) !== '/') return false;
            if (path.split('/').some(function (part) { return part === '..'; })) return false;
            if (!Array.isArray(value.parameters)) return false;
            return value.parameters.every(function (parameter) {
                if (!parameter || typeof parameter !== 'object' || Array.isArray(parameter)) return false;
                if (typeof parameter.name !== 'string' || !parameter.name.trim()) return false;
                if (typeof parameter.param_type !== 'string' || !parameter.param_type.trim()) return false;
                return parameter.required == null || typeof parameter.required === 'boolean';
            });
        }

        function validateManifest(text) {
            var parsed;
            try { parsed = JSON.parse(text); }
            catch (error) { return { error: t('plugins-invalid-manifest', 'The file is not valid JSON.') }; }
            if (!parsed || typeof parsed !== 'object') return { error: t('plugins-invalid-manifest', 'The file is not valid JSON.') };
            if (!String(parsed.name || '').trim()) return { error: t('plugins-invalid-name', 'The manifest needs a plugin name.') };
            if (!String(parsed.version || '').trim()) return { error: t('plugins-invalid-version', 'The manifest needs a version.') };
            if (parsed.functions != null && !Array.isArray(parsed.functions)) return { error: invalidFunction() };
            if (parsed.permissions != null && !Array.isArray(parsed.permissions)) return { error: t('plugins-invalid-permissions', 'Permissions must be a list of non-empty names.') };
            if (parsed.functions && parsed.functions.some(function (value) { return !validFunction(value); })) return { error: invalidFunction() };
            if (parsed.permissions && parsed.permissions.some(function (value) {
                return typeof value !== 'string' || !value.trim() || /[\u0000-\u0020\u007f]/.test(value);
            })) return { error: t('plugins-invalid-permissions', 'Permissions must be a list of non-empty names.') };
            parsed.functions = parsed.functions || [];
            parsed.permissions = parsed.permissions || [];
            return { manifest: parsed };
        }

        function keyedText(node) {
            if (!node) return '';
            var keyed = node.querySelector ? node.querySelector('[data-i18n]') : null;
            if (keyed) {
                var key = keyed.getAttribute('data-i18n');
                var fallback = String(keyed.textContent || '').trim();
                if (key) return t(key, fallback);
            }
            return String(node.textContent || '').trim();
        }

        function noticeText(html) {
            var tpl = document.createElement('template');
            tpl.innerHTML = String(html || '').trim();
            var status = tpl.content.querySelector('#plugins-status');
            var alert = status && status.querySelector('.alert');
            return alert ? keyedText(alert) : '';
        }

        function uploadErrorMessage(html) {
            var tpl = document.createElement('template');
            tpl.innerHTML = String(html || '').trim();
            var root = tpl.content.querySelector('#plugin-list') || tpl.content.firstElementChild;
            var alert = root && root.querySelector('.alert');
            if (!alert) return '';
            var message = keyedText(alert);
            var detail = alert.querySelector('[data-plugin-error-detail]');
            var detailText = detail ? String(detail.textContent || '').trim() : '';
            if (detailText) message += (message ? ': ' : '') + detailText;
            return message;
        }

        function showLoadError(list, status) {
            if (!list) return;
            var copy = loadErrorCopy(status);
            list.setAttribute('data-load-state', copy.state);
            if (copy.state === 'unsupported') list.setAttribute('data-support', 'unsupported');
            list.innerHTML = '';
            var alert = document.createElement('div');
            alert.className = 'alert ' + (copy.state === 'unsupported' ? 'alert-warning' : 'alert-error');
            alert.setAttribute('role', 'alert');
            var heading = document.createElement('strong');
            heading.textContent = copy.title;
            var description = document.createElement('p');
            description.textContent = copy.desc;
            alert.appendChild(heading);
            alert.appendChild(description);
            list.appendChild(alert);
        }

        function syncConfirmAttributes() {
            Array.prototype.forEach.call(document.querySelectorAll('[data-plugin-confirm]'), function (button) {
                var key = button.getAttribute('data-plugin-confirm');
                if (key) button.setAttribute('hx-confirm', t(key, 'Remove this plugin?'));
            });
        }

        return {
            setStatus: setStatus,
            detailRow: detailRow,
            capabilityList: capabilityList,
            validateManifest: validateManifest,
            loadState: loadState,
            loadStatus: loadStatus,
            loadErrorCopy: loadErrorCopy,
            blockedTitle: blockedTitle,
            noticeText: noticeText,
            uploadErrorMessage: uploadErrorMessage,
            showLoadError: showLoadError,
            syncConfirmAttributes: syncConfirmAttributes
        };
    };
})(window);
