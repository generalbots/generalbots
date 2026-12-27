/* #3525 — validate a manifest first, preview the requested changes, keep
 * installation separate from activation and expose a capability drawer.
 * The server signs every accepted manifest; with GB_PLUGIN_SIGNING_KEY unset
 * the list carries data-signing="missing" and this module refuses the upload
 * instead of showing a success message. */
(function () {
    "use strict";
    var pendingFile = null;
    var pendingName = "";
    var pendingVersion = "";
    var lastFocus = null;
    var lastFocusName = "";
    var pluginQuery = "";
    var installing = false;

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
        var preview = el('plugin-preview');
        var status = preview && !preview.hidden ? el('plugin-preview-status') : el('plugins-status');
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

    function signingMissing() {
        var list = el('plugin-list');
        // Fail closed until the server explicitly says signing is configured.
        // An absent attribute means the list fragment has not arrived yet.
        return !list || list.getAttribute('data-signing') !== 'configured';
    }

    function installButton() {
        return document.querySelector('[data-plugin-preview-install]');
    }

    function syncSigningState() {
        var list = el('plugin-list');
        var button = el('pluginUploadBtn');
        if (!list || !button) return;
        var missing = signingMissing();
        var unsupported = !supported();
        button.disabled = missing || unsupported;
        button.setAttribute('aria-disabled', button.disabled ? 'true' : 'false');
        if (unsupported) button.title = t('plugins-unsupported-upload',
            'This service does not support plugin installation. No file was accepted.');
        else if (missing) button.title = t('plugins-signing-missing-title', 'Plugin signing is not configured');
        else button.removeAttribute('title');
        var install = installButton();
        if (install && (missing || unsupported)) {
            install.disabled = true;
            install.title = missing
                ? t('plugins-signing-blocked', 'No manifest can be installed until the server has a signing key.')
                : t('plugins-unsupported-upload', 'This service does not support plugin installation.');
        }
    }

    function cardByName(name) {
        var cards = document.querySelectorAll('.plugin-card');
        for (var i = 0; i < cards.length; i += 1) {
            if (cards[i].getAttribute('data-plugin-name') === name) return cards[i];
        }
        return null;
    }

    function applyPluginSearch() {
        var list = el('plugin-list');
        if (!list) return;
        var query = pluginQuery.trim().toLowerCase();
        var cards = list.querySelectorAll('.plugin-card');
        var visible = 0;
        Array.prototype.forEach.call(cards, function (card) {
            var haystack = [
                card.getAttribute('data-plugin-name') || '',
                card.getAttribute('data-plugin-functions') || '',
                card.textContent || ''
            ].join(' ').toLowerCase();
            var match = !query || haystack.indexOf(query) !== -1;
            card.hidden = !match;
            if (match) visible += 1;
        });
        var notice = list.querySelector('[data-plugin-search-empty]');
        if (!notice) {
            notice = document.createElement('div');
            notice.className = 'empty-state';
            notice.setAttribute('data-plugin-search-empty', 'true');
            list.appendChild(notice);
        }
        notice.textContent = query && !visible
            ? t('plugins-find-empty', 'No installed plugin or command matches this search.')
            : '';
        notice.hidden = !query || visible > 0;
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

    function renderPreview(manifest) {
        var body = el('plugin-preview-body');
        if (!body) return;
        var permissions = Array.isArray(manifest.permissions) ? manifest.permissions : [];
        var functions = Array.isArray(manifest.functions) ? manifest.functions : [];
        var current = cardByName(manifest.name);
        var currentVersion = current
            ? 'v' + (current.getAttribute('data-plugin-version') || '?')
            : t('plugins-preview-not-installed', 'Not installed');
        var note = signingMissing()
            ? t('plugins-signing-blocked', 'No manifest can be installed until the server has a signing key.')
            : t('plugins-preview-note', 'Installation is separate from activation. Only a manifest signed by the server is accepted.');
        body.innerHTML = '<h3>' + esc(manifest.name || '') + ' <span class="plugin-version">v' +
            esc(manifest.version || '?') + '</span></h3>' +
            '<p>' + esc(manifest.description || '') + '</p>' +
            '<h4>' + esc(t('plugins-preview-changes', 'Requested changes')) + '</h4>' +
            '<dl class="plugin-preview-list">' +
            detailRow('plugins-preview-version', 'Manifest version', 'v' + (manifest.version || '?')) +
            detailRow('plugins-preview-current', 'Current installed version', currentVersion) +
            '<div><dt>' + esc(t('plugins-detail-permissions', 'Permissions')) + '</dt><dd>' +
                capabilityList(permissions.join(',')) + '</dd></div>' +
            '<div><dt>' + esc(t('plugins-meta-functions', 'Functions')) + '</dt><dd>' +
                capabilityList(functions.map(function (f) { return f.name || f; }).join(',')) + '</dd></div></dl>' +
            '<p class="plugins-preview-note">' + esc(note) + '</p>';
    }

    function validateManifest(text) {
        var parsed;
        try { parsed = JSON.parse(text); }
        catch (error) { return { error: t('plugins-invalid-manifest', 'The file is not valid JSON.') }; }
        if (!parsed || typeof parsed !== 'object') return { error: t('plugins-invalid-manifest', 'The file is not valid JSON.') };
        if (!String(parsed.name || '').trim()) return { error: t('plugins-invalid-name', 'The manifest needs a plugin name.') };
        if (!String(parsed.version || '').trim()) return { error: t('plugins-invalid-version', 'The manifest needs a version.') };
        if (parsed.functions != null && (!Array.isArray(parsed.functions) || parsed.functions.some(function (fn) {
            if (!fn || typeof fn !== 'object' || Array.isArray(fn) ||
                !String(fn.name || '').trim() || !String(fn.method || '').trim() ||
                !String(fn.path || '').trim() || !Array.isArray(fn.parameters)) return true;
            var method = String(fn.method).trim().toUpperCase();
            var endpoint = String(fn.path).trim();
            if (["GET", "POST", "PUT", "PATCH", "DELETE"].indexOf(method) < 0 ||
                endpoint.charAt(0) !== "/" || endpoint.indexOf("..") >= 0 ||
                /[\s\u0000-\u001f\u007f]/.test(endpoint)) return true;
            return fn.parameters.some(function (parameter) {
                return !parameter || typeof parameter !== 'object' || Array.isArray(parameter) ||
                    !String(parameter.name || '').trim() || !String(parameter.param_type || '').trim() ||
                    typeof parameter.required !== 'boolean';
            });
        }))) return { error: t('plugins-invalid-functions', 'Functions must include valid names, methods, paths, and parameter lists.') };
        if (parsed.permissions != null && (!Array.isArray(parsed.permissions) || parsed.permissions.some(function (permission) {
            return typeof permission !== 'string' || !permission.trim();
        }))) return { error: t('plugins-invalid-permissions', 'Permissions must be a list of non-empty names.') };
        parsed.functions = parsed.functions || [];
        parsed.permissions = parsed.permissions || [];
        return { manifest: parsed };
    }

    function refuseSigning() {
        var input = el('fileInput');
        if (input) input.value = '';
        setStatus(t('plugins-signing-required', 'Plugin signing is not configured on the server'), 'error');
        syncSigningState();
    }

    function clearUploadInput() {
        var input = el('fileInput');
        if (input) input.value = '';
    }

    function openPreview(file) {
        if (!supported()) {
            setStatus(t('plugins-unsupported-upload',
                'This service does not support plugin installation. No file was accepted.'), 'warning');
            return;
        }
        if (signingMissing()) { refuseSigning(); return; }
        var reader = new FileReader();
        reader.onload = function () {
            var result = validateManifest(String(reader.result || ''));
            if (result.error) {
                clearUploadInput();
                setStatus(result.error, 'error');
                return;
            }
            if (signingMissing()) { refuseSigning(); return; }
            pendingFile = file;
            pendingName = String(result.manifest.name);
            pendingVersion = String(result.manifest.version);
            lastFocus = el('pluginUploadBtn') || document.activeElement;
            renderPreview(result.manifest);
            var preview = el('plugin-preview');
            if (!preview) return;
            preview.hidden = false;
            setStatus('', 'success');
            var install = installButton();
            if (install) install.disabled = false;
            var dialog = preview.querySelector('.plugin-preview-dialog');
            dialog.scrollTop = 0;
            dialog.focus();
        };
        reader.onerror = function () {
            clearUploadInput();
            setStatus(t('plugins-upload-failed', 'Upload failed'), 'error');
        };
        reader.readAsText(file);
    }

    function closePreview() {
        var preview = el('plugin-preview');
        if (preview) preview.hidden = true;
        pendingFile = null;
        pendingName = '';
        pendingVersion = '';
        var input = el('fileInput');
        if (input) input.value = '';
        if (lastFocus && lastFocus.isConnected && !lastFocus.disabled) lastFocus.focus();
        else if (el('plugins-find')) el('plugins-find').focus();
    }

    /* Parse the server fragment without touching the page; the caller decides
     * whether the outcome is good enough to replace the current list. */
    function parseListHtml(html) {
        var tpl = document.createElement('template');
        tpl.innerHTML = String(html || '').trim();
        var root = tpl.content.querySelector('#plugin-list') ||
            (tpl.content.firstElementChild && tpl.content.firstElementChild.id === 'plugin-list'
                ? tpl.content.firstElementChild : null);
        return root ? { root: root, current: el('plugin-list') } : null;
    }

    /* Replace the list with the server fragment while keeping the capability
     * flags this module relies on (an error panel has no signing attribute). */
    function commitList(parsed) {
        var root = parsed.root;
        if (parsed.current) {
            ['data-signing', 'data-support'].forEach(function (name) {
                var value = parsed.current.getAttribute(name);
                if (value && !root.getAttribute(name)) root.setAttribute(name, value);
            });
            parsed.current.replaceWith(root);
        }
        if (window.htmx) htmx.process(document.body);
        syncSigningState();
        applyPluginSearch();
        return root;
    }

    /* The server answers a refusal with a real error status and the same
     * fragment. HTMX does not swap an error body, so read the notice the
     * server sent with the replacement list instead of showing a generic
     * failure (#3383). */
    function noticeText(html) {
        var tpl = document.createElement('template');
        tpl.innerHTML = String(html || '').trim();
        var status = tpl.content.querySelector('#plugins-status');
        var alert = status && status.querySelector('.alert');
        return alert ? String(alert.textContent || '').trim() : '';
    }

    function rootCard(root, name, version) {
        var cards = root.querySelectorAll('.plugin-card');
        for (var i = 0; i < cards.length; i += 1) {
            if (cards[i].getAttribute('data-plugin-name') !== name) continue;
            if (!version || cards[i].getAttribute('data-plugin-version') === version) return cards[i];
        }
        return null;
    }

    /* A 200 response is not proof of installation: only the server marker plus
     * the resulting card counts. A legacy server is held to the exact version. */
    function uploadOutcome(root, name, version) {
        var marker = root.getAttribute('data-plugin-upload');
        if (marker === 'denied') return 'denied';
        if (root.getAttribute('data-signing') === 'missing') return 'denied';
        var error = root.querySelector && root.querySelector('.alert-error');
        if (error) return 'denied';
        if (marker === 'installed') return rootCard(root, name, version) ? 'installed' : 'denied';
        return marker ? 'denied' : (rootCard(root, name, version) ? 'installed' : 'denied');
    }

    function installPending() {
        if (installing || !pendingFile || !supported()) return;
        if (signingMissing()) { refuseSigning(); return; }
        installing = true;
        var file = pendingFile;
        var name = pendingName;
        var version = pendingVersion;
        var install = installButton();
        if (install) install.disabled = true;
        setStatus('', 'success');
        var formData = new FormData();
        formData.append('manifest', file);
        fetch('/api/ui/plugins/upload', { method: 'POST', body: formData, credentials: 'same-origin' })
            .then(function (response) {
                /* A refusal carries a real status (400/403/5xx) but keeps the
                 * same fragment, so parse the body either way; only a body that
                 * is not a plugin fragment counts as a hard failure. */
                return response.text();
            }).then(function (html) {
                var parsed = parseListHtml(html);
                if (!parsed) throw new Error(t('plugins-upload-bad-response', 'Upload response invalid'));
                if (uploadOutcome(parsed.root, name, version) === 'installed') {
                    installing = false;
                    commitList(parsed);
                    closePreview();
                    setStatus(t('plugins-installed', 'Plugin installed. Activation is a separate step.'), 'success');
                    return;
                }
                if (parsed.root.getAttribute('data-signing') === 'missing') {
                    installing = false;
                    commitList(parsed);
                    closePreview();
                    setStatus(t('plugins-signing-blocked',
                        'No manifest can be installed until the server has a signing key.'), 'error');
                    return;
                }
                /* A rejected manifest keeps the list: only the status region
                 * changes, so installed capabilities stay visible. */
                installing = false;
                setStatus(t('plugins-upload-denied',
                    'The server did not accept the manifest. Nothing was installed.'), 'error');
                if (install) install.disabled = false;
            }).catch(function (error) {
                installing = false;
                setStatus(t('plugins-upload-failed', 'Upload failed') + ': ' + (error && error.message ? error.message : String(error)), 'error');
                if (install && !signingMissing()) install.disabled = false;
            });
    }

    function openDetails(card) {
        if (!card) return;
        var body = el('plugin-detail-body');
        var drawer = el('plugin-detail');
        if (!body || !drawer) return;
        lastFocus = document.activeElement;
        lastFocusName = card.getAttribute('data-plugin-name') || '';
        var activation = card.getAttribute('data-plugin-status') === 'enabled'
            ? t('plugins-status-enabled', 'Enabled')
            : t('plugins-status-disabled', 'Disabled');
        var runtime = card.getAttribute('data-plugin-runtime') === 'registered'
            ? t('plugins-detail-registered', 'Registered in this server process')
            : t('plugins-detail-not-registered', 'Not registered in this server process');
        var installed = card.getAttribute('data-plugin-installed') === 'signed'
            ? t('plugins-detail-installed', 'Installed — signature verified')
            : t('plugins-detail-not-installed', 'Installed state unknown');
        body.innerHTML = '<h3>' + esc(card.getAttribute('data-plugin-name') || '') + ' <span class="plugin-version">v' +
            esc(card.getAttribute('data-plugin-version') || '?') + '</span></h3>' +
            '<dl class="plugin-detail-list">' +
            detailRow('plugins-detail-runtime', 'Detected runtime support', runtime) +
            detailRow('plugins-detail-install', 'Installation status', installed) +
            detailRow('plugins-detail-version', 'Installed version', 'v' + (card.getAttribute('data-plugin-version') || '?')) +
            detailRow('plugins-detail-activation', 'Activation status', activation) +
            '<div><dt>' + esc(t('plugins-detail-permissions', 'Permissions')) + '</dt><dd>' +
                capabilityList(card.getAttribute('data-plugin-permissions') || '') + '</dd></div>' +
            '<div><dt>' + esc(t('plugins-meta-functions', 'Functions')) + '</dt><dd>' +
                capabilityList(card.getAttribute('data-plugin-functions') || '') + '</dd></div></dl>' +
            '<button type="button" class="btn btn-outline" data-plugin-detail-close>' +
            esc(t('action-close', 'Close')) + '</button>';
        drawer.hidden = false;
        var close = drawer.querySelector('[data-plugin-detail-close]');
        if (close) close.focus();
    }

    function closeDetails() {
        var drawer = el('plugin-detail');
        if (drawer) drawer.hidden = true;
        var focusTarget = lastFocus && lastFocus.isConnected ? lastFocus : cardByName(lastFocusName);
        if (focusTarget) focusTarget.focus();
        else if (el('plugins-find')) el('plugins-find').focus();
    }

    function boot() {
        var btn = el('pluginUploadBtn');
        var input = el('fileInput');
        var search = el('plugins-find');
        if (search) {
            search.value = pluginQuery;
            search.addEventListener('input', function () {
                pluginQuery = search.value;
                applyPluginSearch();
            });
        }
        if (btn && input) {
            btn.addEventListener('click', function () { input.click(); });
            input.addEventListener('change', function () {
                if (signingMissing()) { refuseSigning(); return; }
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
        document.body.addEventListener('htmx:afterSwap', function () {
            syncSigningState();
            applyPluginSearch();
        });
        document.body.addEventListener('htmx:afterSettle', function () {
            syncSigningState();
            applyPluginSearch();
        });
        document.body.addEventListener('htmx:responseError', function (event) {
            if (!event.target) return;
            var xhr = event.detail && event.detail.xhr;
            var body = xhr && xhr.responseText ? xhr.responseText : '';
            /* A refusal (400/403/5xx) from upload/toggle/remove still carries
             * the list fragment, so apply it and keep the server's message. */
            var parsed = parseListHtml(body);
            if (parsed) {
                commitList(parsed);
                setStatus(noticeText(body) || t('plugins-upload-denied',
                    'The server did not accept the manifest. Nothing was installed.'), 'error');
                return;
            }
            if (event.target.id !== 'plugin-list') return;
            var list = event.target;
            list.setAttribute('data-support', 'unsupported');
            list.innerHTML = '<div class="alert alert-warning" role="alert">' +
                esc(t('plugins-unsupported-upload', 'This service does not support plugin installation. No file was accepted.')) +
                '</div>';
            syncSigningState();
        });
        if (window.GBPluginControls) window.GBPluginControls(el, t);
        syncSigningState();
        applyPluginSearch();
    }

    if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', boot);
    else boot();
})();
