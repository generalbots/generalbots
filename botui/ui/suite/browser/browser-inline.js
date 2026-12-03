(function() {
    'use strict';

    var API_BASE = '/api/browser';
    var pages = [];
    var activePage = 0;
    var history = [];
    var historyIndex = -1;

    var urlInput = document.getElementById('browser-url');
    var viewport = document.getElementById('browser-viewport');
    var tabsBar = document.getElementById('browser-tabs-bar');
    var statusText = document.getElementById('browser-status-text');
    var loadingIndicator = document.getElementById('browser-loading-indicator');
    var pageInfo = document.getElementById('browser-page-info');
    var securityInfo = document.getElementById('browser-security-info');
    var protocolIcon = document.getElementById('protocol-icon');

    // #1849 — the in-app footer stays for standalone use, but every state
    // change also publishes to the shared window status bar. Apps never touch
    // the window footer DOM directly.
    function browserMetrics() {
        var page = pages[activePage] || {};
        var metrics = [
            { label: 'Tabs', value: pages.length, title: 'Open browser tabs' }
        ];
        var title = page.title || page.url || 'New Tab';
        if (title) metrics.push({ label: 'Page', value: title, title: page.url || title });
        return metrics;
    }

    function publishStatus(state, text, extra) {
        if (!window.GBStatus || typeof window.GBStatus.set !== 'function') return;
        var payload = {
            state: state || 'ready',
            text: text || 'Ready',
            metrics: browserMetrics(),
            busy: state === 'loading' || state === 'busy',
            progress: state === 'loading' ? { indeterminate: true, label: text || 'Loading...' } : null
        };
        if (extra) {
            Object.keys(extra).forEach(function (key) { payload[key] = extra[key]; });
        }
        window.GBStatus.set('browser', payload);
    }

    function setBrowserStatus(text, state, extra) {
        statusText.textContent = text;
        statusText.dataset.state = state || 'ready';
        publishStatus(state || 'ready', text, extra);
    }

    function isUrl(str) {
        // Also accept same-origin absolute paths (leading "/") such as the
        // Vibe dev-VM preview route (/api/vibe/projects/<id>/vm-preview?port=…).
        // They are real navigation targets, never an internet search query.
        return /^(https?:\/\/|\/|localhost|\d{1,3}\.\d{1,3}\.\d{1,3}\.\d{1,3})/i.test(str);
    }

    function sanitizeHtml(html) {
        var div = document.createElement('div');
        div.textContent = html;
        return div.innerHTML;
    }

    function createPageContent(index) {
        var page = document.createElement('div');
        page.className = 'browser-page' + (index === activePage ? ' active' : '');
        page.dataset.page = index;
        page.innerHTML = '<iframe class="browser-canvas" sandbox="allow-same-origin allow-scripts allow-forms allow-popups" src="about:blank"></iframe>';
        viewport.appendChild(page);
        return page;
    }

    function updateTabs() {
        var html = '';
        for (var i = 0; i < pages.length; i++) {
            var cls = i === activePage ? ' active' : '';
            var title = pages[i].title || 'New Tab';
            html += '<div class="browser-tab' + cls + '" data-idx="' + i + '" onclick="GBBrowser.switchTab(' + i + ')">'
                + '<span class="browser-tab-title">' + sanitizeHtml(title) + '</span>'
                + '<span class="browser-tab-close" onclick="event.stopPropagation();GBBrowser.closeTab(' + i + ')">&times;</span>'
                + '</div>';
        }
        if (pages.length < 10) {
            html += '<button class="browser-tab-add" onclick="GBBrowser.addTab()">+</button>';
        }
        tabsBar.innerHTML = html;
        if (statusText.dataset.state) {
            publishStatus(statusText.dataset.state, statusText.textContent || 'Ready');
        }
    }

    function setLoading(loading) {
        loadingIndicator.style.display = loading ? 'inline' : 'none';
        setBrowserStatus(loading ? 'Loading...' : 'Ready', loading ? 'loading' : 'ready');
    }

    function setSecurityInfo(url) {
        var connection = null;
        if (url && url.indexOf('https://') === 0) {
            protocolIcon.textContent = '\uD83D\uDD12';
            protocolIcon.style.color = 'var(--id-success)';
            securityInfo.textContent = 'Secure';
            securityInfo.style.color = 'var(--id-success)';
            connection = { state: 'connected', text: 'Secure', title: 'HTTPS connection' };
        } else if (url && url.indexOf('http://') === 0) {
            protocolIcon.textContent = '\u26A0\uFE0F';
            protocolIcon.style.color = 'var(--id-warn)';
            securityInfo.textContent = 'Not secure';
            securityInfo.style.color = 'var(--id-warn)';
            connection = { state: 'warn', text: 'Not secure', title: 'Plain HTTP connection' };
        } else {
            protocolIcon.textContent = '\uD83D\uDD10';
            protocolIcon.style.color = 'var(--id-muted)';
            securityInfo.textContent = '';
        }
        if (window.GBStatus && typeof window.GBStatus.set === 'function') {
            window.GBStatus.set('browser', { connection: connection });
        }
    }

    function proxyUrl(targetUrl) {
        return API_BASE + '/proxy?url=' + encodeURIComponent(targetUrl);
    }

    function ensureIframe(pageEl) {
        var iframe = pageEl ? pageEl.querySelector('iframe') : null;
        if (!iframe && pageEl) {
            iframe = document.createElement('iframe');
            iframe.className = 'browser-canvas';
            iframe.setAttribute('sandbox', 'allow-same-origin allow-scripts allow-forms allow-popups');
            iframe.src = 'about:blank';
            pageEl.innerHTML = '';
            pageEl.appendChild(iframe);
        }
        return iframe;
    }

    // Resolve the caller's access token for same-origin iframe auth. The
    // canonical accessor is window.getGBAccessToken() (GBSecurity closure ->
    // gb-access-token -> management_token); older sessions stored the JWT
    // under plain `token` / `gb_token` keys, so fall back to those too.
    function resolveAccessToken() {
        if (window.getGBAccessToken) {
            var t = window.getGBAccessToken();
            if (t) return t;
        }
        return localStorage.getItem('gb-access-token') ||
            sessionStorage.getItem('gb-access-token') ||
            localStorage.getItem('management_token') ||
            localStorage.getItem('token') ||
            localStorage.getItem('gb_token') ||
            '';
    }

    function navigateSameOrigin(url) {
        // Embedded iframes cannot send an Authorization header — the
        // vm-preview/serve routes accept `?token=` instead. Match against the
        // PATHNAME (strip origin/query), because `url` is absolute here
        // (http://host/api/vibe/projects/<id>/vm-preview?port=…) and the
        // `^\/api\/` anchor would never match an absolute http URL — leaving
        // the app in an unauthenticated iframe (403 blank browser).
        var pathname = (url.split('?')[0] || '').replace(/^https?:\/\/[^\/]+/, '');
        var isVmPreview = /^\/api\/vibe\/projects\/[^\/]+\/vm-preview/.test(pathname);
        var isWorkspaceServe = /^\/api\/vibe\/projects\/[^\/]+\/serve\//.test(pathname);
        if ((isVmPreview || isWorkspaceServe) && url.indexOf('token=') === -1) {
            var token = resolveAccessToken();
            if (token) url += (url.indexOf('?') === -1 ? '?' : '&') + 'token=' + encodeURIComponent(token);
        }
        var pageEl = viewport.querySelector('.browser-page[data-page="' + activePage + '"]');
        var iframe = ensureIframe(pageEl);
        if (!iframe) throw new Error('Browser page is unavailable');
        iframe.removeAttribute('srcdoc');
        iframe.src = url;
        pages[activePage].title = url.split('/').pop() || 'Project preview';
        pages[activePage].url = url;
        updateTabs();
        pageInfo.textContent = pages[activePage].title;
        setLoading(false);
        setBrowserStatus('Done', 'ready');
    }

    // Kept local: token comes from resolveAccessToken() in this page.
    function authHeaders() {
        var token = resolveAccessToken();
        return token ? { 'Authorization': 'Bearer ' + token } : {};
    }

    async function fetchViaProxy(url) {
        try {
            setLoading(true);
            setSecurityInfo(url);
            urlInput.value = url;

            var target = new URL(url, window.location.href);
            var isSuite = target.origin === window.location.origin && target.pathname.indexOf('/suite/') === 0;
            var isWorkspaceServe = target.origin === window.location.origin &&
                /^\/api\/vibe\/projects\/[^\/]+\/serve\//.test(target.pathname);
            var isVmPreview = target.origin === window.location.origin &&
                /^\/api\/vibe\/projects\/[^\/]+\/vm-preview/.test(target.pathname);
            if (isSuite || isWorkspaceServe || isVmPreview) {
                navigateSameOrigin(target.href);
                return;
            }

            var resp = await fetch(API_BASE + '/proxy?url=' + encodeURIComponent(url), {
                headers: authHeaders()
            });
            if (!resp.ok) throw new Error('Proxy returned ' + resp.status + (resp.status === 401 ? ' (auth required)' : ''));
            var data = await resp.json();

            var pageEl = viewport.querySelector('.browser-page[data-page="' + activePage + '"]');
            var iframe = ensureIframe(pageEl);
            if (iframe) {
                iframe.srcdoc = data.content || data.html || '<p>No content available</p>';
            }

            pages[activePage].title = data.title || url;
            pages[activePage].url = url;
            updateTabs();

            pageInfo.textContent = data.title || url;
            setBrowserStatus('Done', 'ready');
        } catch (e) {
            setBrowserStatus('Failed: ' + e.message, 'error');
            // Always render the failure inside the page — the initial page has
            // no iframe yet, so a querySelector would find nothing and the
            // error would vanish (blank "New Tab" with a "Ready" status).
            var pageEl = viewport.querySelector('.browser-page[data-page="' + activePage + '"]');
            var iframe = ensureIframe(pageEl);
            if (iframe) {
                iframe.srcdoc = '<div style="padding:40px;text-align:center;color:var(--id-muted);font-family:sans-serif">'
                    + '<h2>Unable to load page</h2>'
                    + '<p>' + sanitizeHtml(e.message) + '</p>'
                    + '<p style="font-size: var(--id-text-xs);color:var(--id-muted)">URL: ' + sanitizeHtml(url) + '</p>'
                    + '</div>';
            }
        } finally {
            // Hide only the spinner — never reset the status text, or a
            // "Failed: ..." message would be clobbered back to "Ready".
            loadingIndicator.style.display = 'none';
        }
    }

    function navigateTo(url) {
        if (!url) return;
        if (!isUrl(url)) {
            url = 'https://www.google.com/search?q=' + encodeURIComponent(url);
        }
        history.push(url);
        historyIndex = history.length - 1;
        document.getElementById('btn-back').disabled = historyIndex <= 0;
        document.getElementById('btn-forward').disabled = true;
        fetchViaProxy(url);
    }

    window.GBBrowser = {
        go: function(url) { navigateTo(url); },

        navigateSearch: function() {
            var q = document.getElementById('browser-search').value.trim();
            if (q) navigateTo(q);
        },

        addTab: function() {
            if (pages.length >= 10) return;
            var idx = pages.length;
            var pageEl = createPageContent(idx);
            pages.push({ title: 'New Tab', url: '', pageEl: pageEl });
            GBBrowser.switchTab(idx);
        },

        closeTab: function(index) {
            if (pages.length <= 1) return;
            pages[index].pageEl.remove();
            pages.splice(index, 1);
            if (activePage >= pages.length) activePage = pages.length - 1;
            for (var i = 0; i < pages.length; i++) {
                pages[i].pageEl.dataset.page = i;
            }
            GBBrowser.switchTab(activePage);
            updateTabs();
        },

        switchTab: function(index) {
            if (index < 0 || index >= pages.length) return;
            if (pages[activePage]) pages[activePage].pageEl.classList.remove('active');
            activePage = index;
            if (pages[activePage]) {
                pages[activePage].pageEl.classList.add('active');
                urlInput.value = pages[activePage].url || '';
                setSecurityInfo(pages[activePage].url);
            }
            updateTabs();
        },

        screenshot: function () {
            if (!navigator.mediaDevices || !navigator.mediaDevices.getDisplayMedia) {
                setBrowserStatus("Screenshots are not supported in this browser", 'warn');
                return;
            }
            navigator.mediaDevices.getDisplayMedia({ video: true })
                .then(function (stream) {
                    var track = stream.getVideoTracks()[0];
                    var video = document.createElement("video");
                    video.srcObject = stream;
                    video.play();
                    video.onloadedmetadata = function () {
                        var canvas = document.createElement("canvas");
                        canvas.width = video.videoWidth;
                        canvas.height = video.videoHeight;
                        canvas.getContext("2d").drawImage(video, 0, 0);
                        track.stop();
                        var url = canvas.toDataURL("image/png");
                        var a = document.createElement("a");
                        a.href = url;
                        a.download = "gb-browser-screenshot-" + Date.now() + ".png";
                        a.click();
                        setBrowserStatus("Screenshot saved", 'success');
                    };
                })
                .catch(function () {
                    setBrowserStatus("Screenshot cancelled", 'warn');
                });
        },

        bookmark: function () {
            var url = (urlInput.value || "").trim();
            if (!url) {
                setBrowserStatus("Nothing to bookmark", 'warn');
                return;
            }
            var key = "gb-browser-bookmarks";
            var list = [];
            try { list = gbStoreGet(key, []); } catch (e) { list = []; }
            if (list.indexOf(url) === -1) list.push(url);
            localStorage.setItem(key, JSON.stringify(list));
            setBrowserStatus("Bookmarked " + url, 'success');
        }
    };

    urlInput.addEventListener('keydown', function(e) {
        if (e.key === 'Enter') {
            e.preventDefault();
            navigateTo(urlInput.value.trim());
        }
    });

    document.getElementById('btn-go').addEventListener('click', function() {
        navigateTo(urlInput.value.trim());
    });

    document.getElementById('btn-back').addEventListener('click', function() {
        if (historyIndex > 0) {
            historyIndex--;
            fetchViaProxy(history[historyIndex]);
            document.getElementById('btn-forward').disabled = false;
            document.getElementById('btn-back').disabled = historyIndex <= 0;
        }
    });

    document.getElementById('btn-forward').addEventListener('click', function() {
        if (historyIndex < history.length - 1) {
            historyIndex++;
            fetchViaProxy(history[historyIndex]);
            document.getElementById('btn-back').disabled = false;
            document.getElementById('btn-forward').disabled = historyIndex >= history.length - 1;
        }
    });

    document.getElementById('btn-refresh').addEventListener('click', function() {
        if (pages[activePage] && pages[activePage].url) {
            fetchViaProxy(pages[activePage].url);
        }
    });

    document.getElementById('btn-home').addEventListener('click', function() {
        var iframe = viewport.querySelector('.browser-page[data-page="' + activePage + '"] iframe');
        if (iframe) iframe.srcdoc = '';
        urlInput.value = '';
        pages[activePage].url = '';
        pages[activePage].title = 'New Tab';
        setSecurityInfo('');
        updateTabs();
    });

    document.getElementById('btn-screenshot').addEventListener('click', function () {
        GBBrowser.screenshot();
    });

    document.getElementById('btn-bookmark').addEventListener('click', function () {
        GBBrowser.bookmark();
    });

    pages.push({ title: 'New Tab', url: '', pageEl: viewport.querySelector('.browser-page[data-page="0"]') });
    updateTabs();
    statusText.dataset.state = 'ready';
    publishStatus('ready', 'Ready');

    // Hover help for the browser chrome through the shared contract.
    if (window.GBStatus && typeof window.GBStatus.registerHelp === 'function') {
        [
            ['btn-back', 'Go back (browser history)'],
            ['btn-forward', 'Go forward (browser history)'],
            ['btn-refresh', 'Reload the current page'],
            ['btn-home', 'Return to the browser start page'],
            ['browser-url', 'Enter a URL or search the web'],
            ['btn-go', 'Open the URL in the address bar'],
            ['btn-screenshot', 'Capture the current screen'],
            ['btn-bookmark', 'Bookmark the current URL'],
            ['btn-agentic', 'Open memory and browser-driver tools']
        ].forEach(function (item) {
            var el = document.getElementById(item[0]);
            if (el) window.GBStatus.registerHelp(el, item[1]);
        });
    }

    // Deep-link: the Vibe shell's Play button opens this window with the
    // project preview URL (window.__gbAppParams__.url or ?url=...).
    function deepLinkUrl() {
        var p = window.__gbAppParams__ || {};
        if (p.url) return String(p.url);
        try { return new URLSearchParams(window.location.search).get('url') || ''; } catch (e) { return ''; }
    }

    document.addEventListener('gb:deep-link', function (e) {
        var d = e.detail || {};
        if (d.appId !== 'browser' || !d.params || !d.params.url) return;
        navigateTo(String(d.params.url));
        if (window.WindowManager && window.WindowManager.focusWindow) {
            window.WindowManager.focusWindow('browser');
        }
    });

    var startUrl = deepLinkUrl();
    if (startUrl) navigateTo(startUrl);
})();
