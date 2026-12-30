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
            // Designer manifests use params and let the runtime supply the verb and path.
            var designer = Object.prototype.hasOwnProperty.call(value, 'params');
            var parameters = designer ? value.params : value.parameters;
            if (designer) {
                if (typeof value.description !== 'string' || typeof value.return_type !== 'string') return false;
                if (value.method == null) method = 'POST';
                if (value.path == null) {
                    if (!/^[a-zA-Z0-9_.-]+$/.test(value.name)) return false;
                    path = '/functions/' + name;
                }
            }
            if (!name || !['GET', 'POST', 'PUT', 'PATCH', 'DELETE'].includes(method)) return false;
            if (!path.startsWith('/') || path.includes('..') || /[\s\u0000-\u001f\u007f]/.test(path)) return false;
            if (!Array.isArray(parameters)) return false;
            return parameters.every(function (parameter) {
                if (!parameter || typeof parameter !== 'object' || Array.isArray(parameter)) return false;
                if (typeof parameter.name !== 'string' || !parameter.name.trim()) return false;
                if (typeof parameter.param_type !== 'string' || !parameter.param_type.trim()) return false;
                if (designer) return typeof parameter.description === 'string' && typeof parameter.required === 'boolean';
                return parameter.required == null || typeof parameter.required === 'boolean';
            });
        }

        function validateManifest(text) {
            var parsed;
            try { parsed = JSON.parse(text); }
            catch (error) { return { error: t('plugins-invalid-manifest', 'The file is not valid JSON.') }; }
            if (!parsed || typeof parsed !== 'object') return { error: t('plugins-invalid-manifest', 'The file is not valid JSON.') };
            if (typeof parsed.name !== 'string' || !parsed.name.trim()) return { error: t('plugins-invalid-name', 'The manifest needs a plugin name.') };
            if (/[\\/]/.test(parsed.name) || parsed.name.includes('..')) return { error: t('plugins-upload-error-name', 'The plugin name must not contain path separators.') };
            if (typeof parsed.version !== 'string' || !parsed.version.trim()) return { error: t('plugins-invalid-version', 'The manifest needs a version.') };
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
            if (copy.state === 'unsupported') return;
            var retry = document.createElement('button');
            retry.type = 'button';
            retry.className = 'btn btn-outline';
            retry.textContent = t('gb-state-retry', 'Try again');
            retry.setAttribute('hx-get', '/api/ui/plugins');
            retry.setAttribute('hx-target', '#plugin-list');
            retry.setAttribute('hx-swap', 'outerHTML');
            retry.setAttribute('hx-disabled-elt', 'this');
            list.appendChild(retry);
            if (window.htmx) window.htmx.process(retry);
        }

        function bindListRequests(parseList, commitList, syncControls) {
            var handled = typeof WeakSet === 'function' ? new WeakSet() : null;
            function handle(event) {
                var detail = event.detail || {};
                var list = document.getElementById('plugin-list');
                if (!list || (detail.target || event.target) !== list) return;
                var xhr = detail.xhr || {};
                if (handled && xhr && typeof xhr === 'object' && handled.has(xhr)) return;
                var body = xhr.responseText || '';
                if (event.type === 'htmx:beforeSwap' && !detail.shouldSwap && xhr.status !== 204) {
                    if (xhr.status < 400) return;
                }
                var parsed = parseList(body);
                var source = detail.requestConfig?.elt || detail.elt || event.target;
                var has = function (attribute) { return !!(source && source.hasAttribute && source.hasAttribute(attribute)); };
                var loading = source === list || has('hx-get');
                if (event.type === 'htmx:beforeSwap') {
                    if (parsed) return;
                    // A login page or an empty response is never a plugin listing.
                    detail.shouldSwap = false;
                }
                if (handled && xhr && typeof xhr === 'object') handled.add(xhr);
                if (loading) {
                    showLoadError(list, xhr.status);
                    syncControls();
                    return;
                }
                if (parsed) commitList(parsed);
                var message = noticeText(body);
                if (!message && source.id === 'pluginReloadBtn') message = t('plugins-reload-failed', 'Could not reload the plugin registry');
                if (!message && has('hx-delete')) message = t('plugins-remove-failed', 'Could not remove the plugin');
                if (!message && [401, 403, 429].includes(xhr.status)) message = loadErrorCopy(xhr.status).desc;
                setStatus(message || t('plugins-toggle-failed', 'Could not change the plugin state'), 'error');
            }
            ['htmx:beforeSwap', 'htmx:responseError', 'htmx:sendError', 'htmx:timeout'].forEach(function (type) {
                document.body.addEventListener(type, handle);
            });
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
            bindListRequests: bindListRequests,
            showLoadError: showLoadError,
            syncConfirmAttributes: syncConfirmAttributes
        };
    };
})(window);
