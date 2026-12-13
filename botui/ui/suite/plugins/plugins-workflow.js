/* #3525 — validate a manifest first, preview the requested changes, keep
 * installation separate from activation and expose a capability drawer. */
(function () {
    "use strict";
    var pendingFile = null;
    var lastFocus = null;

    function t(key, fallback, params) {
        var text = fallback;
        try { if (window.gbT) text = window.gbT(key, fallback, params) || fallback; }
        catch (error) { text = fallback; }
        return Object.keys(params || {}).reduce(function (out, name) {
            return out.split('{' + name + '}').join(String(params[name]));
        }, text);
    }

    function esc(value) {
        return String(value == null ? '' : value)
            .replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;')
            .replace(/"/g, '&quot;').replace(/'/g, '&#39;');
    }

    function el(id) { return document.getElementById(id); }

    function setStatus(message, level) {
        var status = el('plugins-status');
        if (!status) return;
        status.textContent = '';
        if (!message) return;
        var notice = document.createElement('div');
        notice.className = 'alert alert-' + (level || 'warning');
        notice.setAttribute('role', level === 'error' ? 'alert' : 'status');
        notice.textContent = message;
        status.appendChild(notice);
    }

    function supported() {
        var list = el('plugin-list');
        return !!(list && list.getAttribute('data-support') !== 'unsupported');
    }

    function syncSigningState() {
        var list = el('plugin-list');
        var button = el('pluginUploadBtn');
        if (!list || !button) return;
        var missing = list.getAttribute('data-signing') === 'missing';
        var unsupported = !supported();
        button.disabled = missing || unsupported;
        button.setAttribute('aria-disabled', button.disabled ? 'true' : 'false');
        if (unsupported) button.title = t('plugins-unsupported-upload',
            'This service does not support plugin installation. No file was accepted.');
        else if (missing) button.title = t('plugins-signing-missing-title', 'Plugin signing is not configured');
        else button.removeAttribute('title');
    }

    function renderPreview(manifest) {
        var body = el('plugin-preview-body');
        if (!body) return;
        var permissions = Array.isArray(manifest.permissions) ? manifest.permissions : [];
        var functions = Array.isArray(manifest.functions) ? manifest.functions : [];
        body.innerHTML = '<h3>' + esc(manifest.name || '') + ' <span class="plugin-version">v' +
            esc(manifest.version || '?') + '</span></h3>' +
            '<p>' + esc(manifest.description || '') + '</p>' +
            '<h4 data-i18n="plugins-preview-changes">Requested changes</h4>' +
            '<dl class="plugin-preview-list">' +
            '<div><dt data-i18n="plugins-detail-version">Installed version</dt><dd>v' + esc(manifest.version || '?') + '</dd></div>' +
            '<div><dt data-i18n="plugins-detail-permissions">Permissions</dt><dd>' +
                (permissions.length ? permissions.map(function (p) { return '<span class="meta-item">' + esc(p) + '</span>'; }).join(' ') : '—') +
            '</dd></div>' +
            '<div><dt data-i18n="plugins-meta-functions">Functions</dt><dd>' +
                (functions.length ? functions.map(function (f) { return '<span class="meta-item">' + esc(f.name || f) + '</span>'; }).join(' ') : '—') +
            '</dd></div></dl>' +
            '<p class="plugins-preview-note">' + esc(t('plugins-preview-note',
                'Installation is separate from activation. The plugin is enabled only after a supported, signed manifest is accepted.')) + '</p>';
    }

    function validateManifest(text) {
        var parsed;
        try { parsed = JSON.parse(text); }
        catch (error) { return { error: t('plugins-invalid-manifest', 'The file is not valid JSON.') }; }
        if (!parsed || typeof parsed !== 'object') return { error: t('plugins-invalid-manifest', 'The file is not valid JSON.') };
        if (!String(parsed.name || '').trim()) return { error: t('plugins-invalid-name', 'The manifest needs a plugin name.') };
        if (!String(parsed.version || '').trim()) return { error: t('plugins-invalid-version', 'The manifest needs a version.') };
        if (parsed.functions != null && !Array.isArray(parsed.functions)) return { error: t('plugins-invalid-functions', 'Functions must be a list.') };
        if (parsed.permissions != null && !Array.isArray(parsed.permissions)) return { error: t('plugins-invalid-permissions', 'Permissions must be a list.') };
        parsed.functions = parsed.functions || [];
        parsed.permissions = parsed.permissions || [];
        return { manifest: parsed };
    }

    function openPreview(file) {
        if (!supported()) {
            setStatus(t('plugins-unsupported-upload',
                'This service does not support plugin installation. No file was accepted.'), 'warning');
            return;
        }
        var reader = new FileReader();
        reader.onload = function () {
            var result = validateManifest(String(reader.result || ''));
            if (result.error) {
                setStatus(result.error, 'error');
                return;
            }
            pendingFile = file;
            lastFocus = document.activeElement;
            renderPreview(result.manifest);
            var preview = el('plugin-preview');
            if (preview) preview.hidden = false;
            var install = preview && preview.querySelector('[data-plugin-preview-install]');
            if (install) install.focus();
        };
        reader.onerror = function () {
            setStatus(t('plugins-upload-failed', 'Upload failed'), 'error');
        };
        reader.readAsText(file);
    }

    function closePreview() {
        var preview = el('plugin-preview');
        if (preview) preview.hidden = true;
        pendingFile = null;
        var input = el('fileInput');
        if (input) input.value = '';
        if (lastFocus && lastFocus.isConnected) lastFocus.focus();
    }

    function installPending() {
        if (!pendingFile || !supported()) return;
        var file = pendingFile;
        var install = document.querySelector('[data-plugin-preview-install]');
        if (install) install.disabled = true;
        setStatus('', 'success');
        var formData = new FormData();
        formData.append('manifest', file);
        fetch('/api/ui/plugins/upload', { method: 'POST', body: formData, credentials: 'same-origin' })
            .then(function (response) {
                if (!response.ok) {
                    return response.text().then(function (body) {
                        throw new Error('HTTP ' + response.status + (body ? ': ' + body.slice(0, 120) : ''));
                    });
                }
                return response.text();
            }).then(function (html) {
                var list = el('plugin-list');
                if (!list) throw new Error(t('plugins-upload-failed', 'Upload failed'));
                var tpl = document.createElement('template');
                tpl.innerHTML = String(html || '').trim();
                var root = tpl.content.querySelector('#plugin-list') ||
                    (tpl.content.firstElementChild && tpl.content.firstElementChild.id === 'plugin-list' ? tpl.content.firstElementChild : null);
                if (!root) throw new Error(t('plugins-upload-bad-response', 'Upload response invalid'));
                list.replaceWith(root);
                if (window.htmx) htmx.process(document.body);
                syncSigningState();
                closePreview();
                setStatus(t('plugins-installed', 'Plugin installed. Activation is a separate step.'), 'success');
            }).catch(function (error) {
                setStatus(t('plugins-upload-failed', 'Upload failed') + ': ' + (error && error.message ? error.message : String(error)), 'error');
                if (install) install.disabled = false;
            });
    }

    function openDetails(card) {
        if (!card) return;
        var body = el('plugin-detail-body');
        var drawer = el('plugin-detail');
        if (!body || !drawer) return;
        lastFocus = document.activeElement;
        var permissions = (card.getAttribute('data-plugin-permissions') || '').split(',').filter(Boolean);
        var runtime = supported() ? t('plugins-runtime-supported', 'Supported by this server')
            : t('plugins-runtime-unsupported', 'Not supported by this server');
        body.innerHTML = '<h3>' + esc(card.getAttribute('data-plugin-name') || '') + ' <span class="plugin-version">v' +
            esc(card.getAttribute('data-plugin-version') || '?') + '</span></h3>' +
            '<dl class="plugin-detail-list">' +
            '<div><dt data-i18n="plugins-detail-runtime">Detected runtime support</dt><dd>' + esc(runtime) + '</dd></div>' +
            '<div><dt data-i18n="plugins-detail-version">Installed version</dt><dd>v' + esc(card.getAttribute('data-plugin-version') || '?') + '</dd></div>' +
            '<div><dt data-i18n="plugins-detail-permissions">Permissions</dt><dd>' +
                (permissions.length ? permissions.map(function (p) { return '<span class="meta-item">' + esc(p) + '</span>'; }).join(' ') : '—') + '</dd></div>' +
            '<div><dt data-i18n="plugins-detail-activation">Last activation result</dt><dd>' +
                esc(card.getAttribute('data-plugin-status') || '') + '</dd></div></dl>' +
            '<button type="button" class="btn btn-outline" data-plugin-detail-close data-i18n="action-close">Close</button>';
        drawer.hidden = false;
        var close = drawer.querySelector('h2');
        if (close) close.focus();
    }

    function closeDetails() {
        var drawer = el('plugin-detail');
        if (drawer) drawer.hidden = true;
        if (lastFocus && lastFocus.isConnected) lastFocus.focus();
    }

    function bindChat() {
        var host = el('plugins-chat-host');
        if (!host || !window.GBEntityChat || typeof window.GBEntityChat.attach !== 'function') return;
        var trigger = document.createElement('button');
        trigger.type = 'button';
        trigger.className = 'btn btn-outline gb-entity-chat-trigger';
        trigger.textContent = t('plugins-ask-chat', 'Explain these permissions');
        trigger.addEventListener('click', function () {
            window.GBEntityChat.attach(host, {
                id: 'plugins',
                entity: { type: 'app', id: 'plugins', name: t('plugins-chat-context', 'Plugin capabilities') },
                context: t('plugins-chat-context', 'Plugin capabilities'),
                question: t('plugins-chat-question', 'Explain these permission categories.'),
                recheck: function () {
                    return fetch('/api/ui/plugins', { credentials: 'same-origin' })
                        .then(function (response) { return response.ok; }).catch(function () { return false; });
                }
            });
            var field = host.querySelector('.gb-entity-question');
            if (field) field.focus();
        });
        var header = document.querySelector('.container[data-gb-app="plugins"] .header');
        if (header) header.insertBefore(trigger, el('pluginUploadBtn'));
    }

    function boot() {
        var btn = el('pluginUploadBtn');
        var input = el('fileInput');
        if (btn && input) {
            btn.addEventListener('click', function () { input.click(); });
            input.addEventListener('change', function () {
                if (this.files && this.files[0]) openPreview(this.files[0]);
            });
        }
        document.addEventListener('click', function (event) {
            if (event.target.closest('[data-plugin-detail-close]')) { closeDetails(); return; }
            if (event.target.closest('[data-plugin-preview-cancel]')) { closePreview(); return; }
            if (event.target.closest('[data-plugin-preview-install]')) { installPending(); return; }
            var details = event.target.closest('[data-plugin-details]');
            if (details) {
                var card = details.closest('.plugin-card');
                if (card) openDetails(card);
            }
        });
        document.addEventListener('keydown', function (event) {
            if (event.key !== 'Escape') return;
            if (el('plugin-preview') && !el('plugin-preview').hidden) closePreview();
            else if (el('plugin-detail') && !el('plugin-detail').hidden) closeDetails();
        });
        document.body.addEventListener('htmx:afterSwap', syncSigningState);
        document.body.addEventListener('htmx:afterSettle', syncSigningState);
        document.body.addEventListener('htmx:responseError', function (event) {
            if (!event.target || event.target.id !== 'plugin-list') return;
            var list = event.target;
            list.setAttribute('data-support', 'unsupported');
            list.innerHTML = '<div class="alert alert-warning" role="alert">' +
                esc(t('plugins-unsupported-upload', 'This service does not support plugin installation. No file was accepted.')) +
                '</div>';
            syncSigningState();
        });
        bindChat();
        syncSigningState();
    }

    if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', boot);
    else boot();
})();
