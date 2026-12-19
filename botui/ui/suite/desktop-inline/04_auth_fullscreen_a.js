            (function() {
                var urlParams = new URLSearchParams(window.location.search);
                if (urlParams.get('fullscreen') === 'true') {
                    document.body.classList.add('fullscreen');
                }
                var fragParams = new URLSearchParams(window.location.hash.replace(/^#/, ''));
                var cloudToken = fragParams.get('gb_token') || fragParams.get('token') || urlParams.get('token');
                if (cloudToken) {
                    var u = new URL(window.location.href);
                    ['token', 'email', 'name', 'gb_token', 'gb_state', 'gb_ts'].forEach(function (k) { u.searchParams.delete(k); });
                    u.hash = '';
                    /* #SSO — never copy the credential into JavaScript storage.
                     * The server-side hop validates it, sets the HttpOnly
                     * cookie and redirects to the clean URL; a host outside the
                     * cookie domain still receives the legacy localStorage
                     * hand-off from that hop. */
                    var st = window.GB_SSO_STATE ? window.GB_SSO_STATE.create() : null;
                    if (st) { u.searchParams.set('state', st.state); u.searchParams.set('ts', String(st.ts)); }
                    window.location.replace('/api/auth/suite-sso?token=' + encodeURIComponent(cloudToken) + '&redirect=' + encodeURIComponent(u.pathname + u.search));
                    return;
                }
            })();

            /* #SSO — the login domain sets `gb-access-token` as an HttpOnly
             * cookie scoped to the platform domain, so the suite must accept a
             * cookie-only session: no token in localStorage and none in the
             * URL. `/api/auth` reads that cookie server-side (same credential
             * the chat WebSocket handshake resolves), so one probe tells the
             * boot gate whether the caller is signed in. */
            var ssoCookieSessionProbe = null;
            function resolveSsoCookieSession(botName) {
                if (window.GBSession && typeof window.GBSession.probe === "function") {
                    /* GBSession is the single owner of the `/api/auth` probe.
                     * Its `ready` promise already ran once; this call reuses the
                     * same answer or probes for the route's bot and hydrates
                     * `__GB_COOKIE_SESSION__` / `__GB_SESSION__` in one place. */
                    ssoCookieSessionProbe = window.GBSession.probe(botName);
                    return ssoCookieSessionProbe.then(function (auth) {
                        if (!auth || auth.is_authenticated !== true) return null;
                        return window.__GB_SESSION__;
                    });
                }
                if (ssoCookieSessionProbe) return ssoCookieSessionProbe;
                var localToken = null;
                try {
                    localToken = window.getGBAccessToken && window.getGBAccessToken();
                } catch (e) { localToken = null; }
                if (localToken) {
                    window.__GB_COOKIE_SESSION__ = false;
                    ssoCookieSessionProbe = Promise.resolve(null);
                    return ssoCookieSessionProbe;
                }
                var url = "/api/auth?bot_name=" + encodeURIComponent(botName || "default");
                ssoCookieSessionProbe = fetch(url, { credentials: "same-origin" })
                    .then(function (resp) { return resp.ok ? resp.json() : null; })
                    .then(function (auth) {
                        if (!auth || auth.is_authenticated !== true) {
                            window.__GB_COOKIE_SESSION__ = false;
                            return null;
                        }
                        window.__GB_COOKIE_SESSION__ = true;
                        window.__GB_SESSION__ = {
                            user_id: auth.user_id || "",
                            session_id: auth.session_id || "",
                            bot_id: auth.bot_id || "",
                            role: auth.role || ""
                        };
                        return window.__GB_SESSION__;
                    })
                    .catch(function () {
                        window.__GB_COOKIE_SESSION__ = false;
                        return null;
                    });
                return ssoCookieSessionProbe;
            }
            window.gbResolveCookieSession = resolveSsoCookieSession;


            document.addEventListener("DOMContentLoaded", async () => {
                if (typeof window.WindowManager !== "undefined") {
                    window.wm = window.WindowManager;
                } else {
                    console.error(
                        "WindowManager class not loaded from window-manager.js",
                    );
                }

                var autoApp =
                    new URLSearchParams(window.location.search).get("app") ||
                    (new URLSearchParams(window.location.search).get("vibe")
                        ? "vibe"
                        : "");
                if (autoApp === "vibe") {
                    try {
                        if (localStorage.getItem("gb.vibe.closed") === "1") {
                            autoApp = "";
                        }
                    } catch (e) {
                    }
                }
                if (autoApp && typeof window.openDeepLink === "function") {
                    var launched = false;
                    var launch = function () {
                        if (launched) return;
                        launched = true;
                        window.openDeepLink(autoApp, {});
                    };
                    if (window.__gbAppsCatalogLoaded) {
                        launch();
                    } else {
                        var timer = setTimeout(launch, 4000);
                        window.addEventListener(
                            "gb-apps-catalog-loaded",
                            function () {
                                clearTimeout(timer);
                                launch();
                            },
                            { once: true }
                        );
                    }
                }

                if (typeof window.ThemeManager !== "undefined") {
                    window.ThemeManager.init();
                }

                try {
                    const resp = await fetch("/api/product");
                    if (resp.ok) {
                        window.productConfig = await resp.json();
                        var shellQuery = new URLSearchParams(location.search).get("shell");
                        var storedShell = "";
                        try { storedShell = localStorage.getItem("gb-shell-override") || ""; } catch (e) {   }
                        var requestedShell = (shellQuery === "desktop" || shellQuery === "assistant") ? shellQuery : storedShell;
                        var productShell = (window.productConfig && window.productConfig.shell === "assistant") ? "assistant" : "desktop";
                        var activeShell = (requestedShell === "desktop" || requestedShell === "assistant") ? requestedShell : productShell;
                        if (activeShell === "assistant") {
                            location.replace("/suite/assistant/assistant.html" + location.search);
                            return;
                        }
                        if (window.productConfig && window.productConfig.sidebar === false) {
                            document.body.classList.add("sidebar-hidden");
                        }
                        if (window.productConfig && window.productConfig.search_enabled === false) {
                            var searchWrap = document.getElementById("taskbarSearchWrap");
                            if (searchWrap) { searchWrap.remove(); }
                        }
                    }
                } catch (e) {
                    console.warn("Failed to load product config:", e);
                }

                var noSecurity = window.productConfig && window.productConfig.no_security === true;
                if (noSecurity) {
                    window.__BOT_IS_PUBLIC__ = true;
                    document.documentElement.classList.remove('gb-auth-gate');
                }

                const pathParts = window.location.pathname.split('/');
                const pathName = pathParts[1] || '';
                const routeParams = {};
                try {
                    const routeQuery = new URLSearchParams(window.location.search);
                    ["category", "provider", "transaction_id", "account_id", "statement_id", "platform_id", "period", "file_key", "view", "tab", "job"].forEach(function (key) {
                        var value = routeQuery.get(key);
                        if (value !== null && value !== "") routeParams[key] = value;
                    });
                } catch (e) {   }
                let routeName = pathName === 'sources' ? 'integrations' : pathName;
                const SUITE_APP_ROUTES = new Set(['chat', 'browser', 'terminal', 'drive', 'docs', 'sheet', 'slides', 'paper', 'notepad', 'notes', 'minutes', 'tasks', 'mail', 'calendar', 'meet', 'research', 'learn', 'analytics', 'dashboards', 'monitoring', 'governance', 'people', 'xrm', 'tickets', 'billing', 'products', 'video', 'player', 'canvas', 'social', 'project', 'goals', 'workspace', 'designer', 'vibe', 'integrations', 'erp', 'fraud', 'attendant', 'banking', 'biometry', 'brazil', 'campaigns', 'database', 'desktop', 'email', 'handoff', 'hr', 'itsm', 'kyc', 'lists', 'o365', 'plan', 'plugins', 'pos', 'retail', 'tax', 'timeclock', 'tools', 'vision', 'sources', 'settings', 'about', 'assistant', 'audit', 'automations', 'calculator', 'clock', 'editor', 'jukebox', 'memory', 'photos', 'recycle', 'snapshot', 'store', 'timer', 'weather', 'widgets']);
                var allApps = (window.__GBWindowManager && window.__GBWindowManager.APPS_REGISTRY) || [];
                let routeApp = (window.APPS_REGISTRY || []).find(
                    (app) => app.id === routeName,
                ) || allApps.find((app) => app.id === routeName)
                  || (SUITE_APP_ROUTES.has(routeName)
                      ? {
                          id: routeName,
                          title: routeName.charAt(0).toUpperCase() + routeName.slice(1),
                          hxGet: "/suite/" + routeName + "/" + routeName + ".html",
                        }
                      : null);
                // #3533 — path routes resolve through the same resolver as deep
                // links, so they focus or open the registered app instead of a
                // blank shell. #4385 — general /banking maps to Integrations ->
                // Banking while record-specific /banking?transaction_id=... keeps
                // the legacy reconciliation app and parameters.
                const compat = window.__GBWindowManager;
                if (compat && typeof compat.resolveAppId === "function" && routeName) {
                    const resolvedRoute = compat.resolveAppId(routeName, routeParams, "route");
                    if (resolvedRoute && resolvedRoute.status !== "unknown") {
                        routeName = resolvedRoute.id;
                        Object.keys(resolvedRoute.params || {}).forEach(function (key) { routeParams[key] = resolvedRoute.params[key]; });
                        routeApp = (window.APPS_REGISTRY || []).find(
                            (app) => app.id === resolvedRoute.id,
                        ) || allApps.find((app) => app.id === resolvedRoute.id) ||
                          (SUITE_APP_ROUTES.has(resolvedRoute.id)
                              ? {
                                  id: resolvedRoute.id,
                                  title: resolvedRoute.id.charAt(0).toUpperCase() + resolvedRoute.id.slice(1),
                                  hxGet: resolvedRoute.url || ("/suite/" + resolvedRoute.id + "/" + resolvedRoute.id + ".html"),
                                }
                              : routeApp);
                    }
                }
                const staticShell = pathName === 'suite' || pathName === 'auth';
                const botName = window.__INITIAL_BOT_NAME__ ||
                    (routeApp || staticShell ? 'default' : routeName) || 'default';
                window.__INITIAL_BOT_NAME__ = botName;

                var authDenied = false;
                if (noSecurity || window.__GB_IS_SPLASH__) { } else try {
                    var cookieSession = await resolveSsoCookieSession(botName);
                    if (cookieSession) {
                        if (window.GBSidebar && window.GBSidebar.refreshUser) {
                            window.GBSidebar.refreshUser();
                        }
                        if (typeof window.updateLoginButton === "function") {
                            window.updateLoginButton();
                        }
                    }

                    if (botName && botName !== 'default') {
                        const resp = await fetch('/api/bot/public?bot_name=' + encodeURIComponent(botName) + '&_=' + Date.now());
                        if (resp.ok) {
                            const config = await resp.json();
                            const isPub = config.is_public === 'true' || config.is_public === true;
                            if (isPub) {
                                window.__BOT_IS_PUBLIC__ = true;
                                var isAuth = false;
                                try {
                                    isAuth = !!(window.getGBAccessToken && window.getGBAccessToken());
                                } catch (e) { window.gbLogError ? gbLogError(e, "launch") : console.error("launch", e); }
                                if (!isAuth) {
                                    try {
                                        isAuth = !!(localStorage.getItem("gb-access-token") ||
                                            sessionStorage.getItem("gb-access-token") ||
                                            localStorage.getItem("management_token"));
                                    } catch (e) { window.gbLogError ? gbLogError(e, "launch") : console.error("launch", e); }
                                }
                                if (!isAuth) {
                                    try {
                                        isAuth = new URLSearchParams(window.location.search).has("token");
                                    } catch (e) { window.gbLogError ? gbLogError(e, "launch") : console.error("launch", e); }
                                }
                                isAuth = isAuth || !!cookieSession;
                                const sidebar = document.getElementById('chatSidebar');
                                if (sidebar && !isAuth) {
                                    sidebar.classList.add('anon-limited');
                                }
                            } else {
                                window.__BOT_IS_PUBLIC__ = false;
                                var isAuthPriv = !!(window.getGBAccessToken && window.getGBAccessToken());
                                if (!isAuthPriv) {
                                    try {
                                        isAuthPriv = !!(localStorage.getItem("gb-access-token") ||
                                            sessionStorage.getItem("gb-access-token") ||
                                            localStorage.getItem("management_token")) ||
                                            new URLSearchParams(window.location.search).has("token");
                                    } catch (e) { window.gbLogError ? gbLogError(e, "launch") : console.error("launch", e); }
                                }
                                isAuthPriv = isAuthPriv || !!cookieSession;
                                if (!isAuthPriv) {
                                    authDenied = true;
                                    window.location.href = (window.GB_LOGIN_URL || '/login') + '?redirect=' + encodeURIComponent(window.location.href);
                                }
                            }
                        } else {
                            console.warn('Bot public-status check failed (HTTP ' + resp.status + ') — requiring authentication');
                            authDenied = true;
                            window.location.href = (window.GB_LOGIN_URL || '/login') + '?redirect=' + encodeURIComponent(window.location.href);
                        }
                    }
                } catch (e) {
                    console.warn('Failed to check bot public status:', e);
                    authDenied = true;
                    window.location.href = (window.GB_LOGIN_URL || '/login') + '?redirect=' + encodeURIComponent(window.location.href);
                }
                if (authDenied) {
                    return;  
                }
                document.documentElement.classList.remove('gb-auth-gate');
                
                if (routeApp && routeApp.id === "vibe") {
                    try {
                        if (localStorage.getItem("gb.vibe.closed") === "1") {
                            routeApp = null;
                        }
                    } catch (e) {
                    }
                }
                if (window.wm) {
                    try {
                        var defaultAppId = (window.productConfig && window.productConfig.suite_default_app) || "chat";
                        var defaultEntry = (window.APPS_REGISTRY || []).find(function(a) { return a.id === defaultAppId; });
                        if (!defaultEntry) {
                            defaultEntry = {
                                id: defaultAppId,
                                title: defaultAppId.charAt(0).toUpperCase() + defaultAppId.slice(1),
                                hxGet: "/suite/partials/" + defaultAppId + ".html",
                            };
                        }
                        const initialApp = routeApp || defaultEntry;
                        window.__gbAppParams__ = Object.assign({}, window.__gbAppParams__ || {}, routeParams || {});
                        var bootAttempts = 0;
                        var bootApp = async function () {
                            bootAttempts += 1;
                            var response = await fetch(initialApp.hxGet, {
                                credentials: "same-origin",
                                cache: "no-store"
                            });
                            if (!response.ok) throw new Error("HTTP " + response.status);
                            var htmlContent = await response.text();
                            window.wm.open(initialApp.id, initialApp.title, htmlContent);
                        };
                        try {
                            await bootApp();
                        } catch (bootError) {
                            // #4142 — retry only the idempotent partial fetch. A
                            // failed shell boot must never invent a successful
                            // save or loop forever; the recovery surface keeps
                            // the requested app/hash and lets the user retry.
                            var retry = function () {
                                if (bootAttempts >= 3) {
                                    window.location.reload();
                                    return;
                                }
                                if (window.GBDiagnostics && typeof window.GBDiagnostics.recovery === "function") {
                                    window.GBDiagnostics.recovery({
                                        detail: "Retry " + bootAttempts + " of 3. Your session and local drafts are unchanged.",
                                        retry: async function () {
                                            try {
                                                await bootApp();
                                                if (typeof window.GBDiagnostics.closeRecovery === "function") {
                                                    window.GBDiagnostics.closeRecovery();
                                                }
                                                if (typeof window.gbHideBootSplash === "function") window.gbHideBootSplash();
                                            } catch (retryError) {
                                                retry();
                                            }
                                        }
                                    });
                                } else {
                                    window.location.reload();
                                }
                            };
                            retry();
                            return;
                        }
                        if (window.GBTAURI && typeof window.GBTAURI.signalBootReady === "function") {
                            window.GBTAURI.signalBootReady();
                        }
                        if (typeof window.gbHideBootSplash === "function") {
                            window.gbHideBootSplash();
                        }
                    } catch (err) {
                        console.error("Failed to auto-open suite app:", err);
                    }
                }
            });

            var deferIdle = function (fn) {
                if (typeof window.requestIdleCallback === "function") return window.requestIdleCallback(fn, { timeout: 800 });
                return window.setTimeout(fn, 1);
            };
            window.gbDeferIdle = deferIdle;

            document.body.addEventListener("htmx:afterRequest", function () {
                if (window.ThemeManager) {
                    const container = document.getElementById(
                        "themeSelectorContainer",
                    );
                    if (container && !container.hasChildNodes()) {
                        window.ThemeManager.init();
                    }
                }
            });

            (function () {
                var savedWall = localStorage.getItem("gb-wallpaper") || "default";
                document.body.setAttribute("data-wallpaper", savedWall);

                var workspace = document.getElementById("desktop-content");
                if (!workspace) return;

                var menu = null;
                function closeDesktopMenu() {
                    if (menu) {
                        menu.remove();
                        menu = null;
                    }
                    document.removeEventListener("click", closeDesktopMenu);
                }

                function openDesktopMenu(x, y) {
                    closeDesktopMenu();
                    menu = document.createElement("div");
                    menu.className = "desktop-context-menu";
                    menu.style.left = Math.min(x, window.innerWidth - 190) + "px";
                    menu.style.top = Math.min(y, window.innerHeight - 150) + "px";
                    menu.innerHTML =
                        '<div class="desktop-context-item" onclick="if(window.GBOpen){window.GBOpen.app(\'settings\',{});}else if(window.openDeepLink){window.openDeepLink(\'settings\',{});}">' +
                        '<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 0 1 0 2.83 2 2 0 0 1-2.83 0l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 0 1-2 2 2 2 0 0 1-2-2v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 0 1-2.83 0 2 2 0 0 1 0-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 0 1 0-4h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 0 1 0-2.83 2 2 0 0 1 2.83 0l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 0 1 2-2 2 2 0 0 1 2 2v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 0 1 2.83 0 2 2 0 0 1 0 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9a1.65 1.65 0 0 0 1.51 1H21a2 2 0 0 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z"/></svg>' +
                        '<span>Settings</span></div>' +
                        '<div class="desktop-context-item" onclick="window.location.reload()">' +
                        '<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M23 4v6h-6"/><path d="M1 20v-6h6"/><path d="M3.51 9a9 9 0 0 1 14.85-3.36L23 10"/><path d="M20.49 15a9 9 0 0 1-14.85 3.36L1 14"/></svg>' +
                        '<span>Refresh</span></div>' +
                        '<div class="desktop-context-item" onclick="window.WindowManager && window.WindowManager.toggleStartMenu()">' +
                        '<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><rect x="3" y="3" width="7" height="7" rx="1.5"/><rect x="14" y="3" width="7" height="7" rx="1.5"/><rect x="3" y="14" width="7" height="7" rx="1.5"/><rect x="14" y="14" width="7" height="7" rx="1.5"/></svg>' +
                        '<span>Start Menu</span></div>' +
                        '<div class="desktop-context-separator"></div>' +
                        '<div class="desktop-context-item" onclick="window.GBWidgets && window.GBWidgets.openPicker(event)">' +
                        '<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><rect x="3" y="3" width="7" height="7" rx="1"/><rect x="14" y="3" width="7" height="7" rx="1"/><rect x="3" y="14" width="7" height="7" rx="1"/><rect x="14" y="14" width="7" height="7" rx="1"/></svg>' +
                        '<span>Add widget…</span></div>' +
                        '<div class="desktop-context-item" onclick="window.GBWidgets && window.GBWidgets.addWebPrompt()">' +
                        '<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><circle cx="12" cy="12" r="10"/><line x1="2" y1="12" x2="22" y2="12"/><path d="M12 2a15.3 15.3 0 0 1 4 10 15.3 15.3 0 0 1-4 10 15.3 15.3 0 0 1-4-10 15.3 15.3 0 0 1 4-10z"/></svg>' +
                        '<span>Add web page widget…</span></div>';
                    document.body.appendChild(menu);
                    document.addEventListener("click", closeDesktopMenu);
                }

                workspace.addEventListener("contextmenu", function (e) {
                    if (e.target !== workspace) return;
                    e.preventDefault();
                    openDesktopMenu(e.clientX, e.clientY);
                });

                window.addEventListener("storage", function (e) {
                    if (e.key === "gb-wallpaper" && e.newValue) {
                        document.body.setAttribute("data-wallpaper", e.newValue);
                    }
                });

                window.addEventListener("gb-wallpaper-changed", function (e) {
                    if (e.detail && e.detail.name) {
                        document.body.setAttribute(
                          "data-wallpaper",
                          e.detail.name,
                        );
                    }
                });
            })();

            deferIdle(function () {
                if (window.GBWidgets) {
                    window.GBWidgets.init(document.getElementById("desktop-content"));
                }
                if (window.GBPinnedLauncher) {
                    window.GBPinnedLauncher.init();
                }
                if (window.GBDesktopShortcuts) {
                    window.GBDesktopShortcuts.init(document.getElementById("desktop-content"));
                }
                if (window.VirtualDesktops) {
                    window.VirtualDesktops.init(document.getElementById("desktop-content"));
                }
                if (window.GBOSLock && window.GBOSLock.isOsEdition()) {
                    if (window.ControlCenter) window.ControlCenter.init();
                    if (window.LockScreen) window.LockScreen.init();
                }
                if (window.GBToasts) {
                    window.GBToasts.init();
                }
                if (window.Spotlight) {
                    window.Spotlight.init();
                }
                if (window.AgentExecutor) {
                    window.AgentExecutor.init();
                }
            });

            function initAuthUI() {
                if (typeof updateLoginButton === "function") updateLoginButton();
                window.addEventListener("gb:auth:login", function () {
                    if (typeof updateLoginButton === "function") updateLoginButton();
                });
                window.addEventListener("gb:auth:logout", function () {
                    if (typeof updateLoginButton === "function") updateLoginButton();
                });
                window.addEventListener("gb:auth:expired", function () {
                    if (typeof updateLoginButton === "function") updateLoginButton();
                });
            }

            if (window.GBSecurity && window.GBSecurity.initialized) {
                initAuthUI();
            } else {
                window.addEventListener("gb:security:ready", initAuthUI);
                setTimeout(initAuthUI, 1000);
            }
