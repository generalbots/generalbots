"use strict";
/* Never keep credentials in the address bar or browser history. */
(function scrubCredentialQuery() {
    if (typeof window === 'undefined') return;
    try {
        var url = new URL(window.location.href), changed = false;
        ['email', 'password', 'passwd', 'pwd', 'pass', 'token', 'access_token', 'refresh_token', 'id_token', 'gb_token', 'code', 'state'].forEach(function (key) {
            if (url.searchParams.has(key)) { url.searchParams.delete(key); changed = true; }
        });
        if (changed && window.history && typeof window.history.replaceState === 'function') {
            window.history.replaceState(null, '', url.pathname + url.search + url.hash);
        }
    } catch (_) {}
})();
(function () {
    var lang = "pt";
    try {
        var stored = localStorage.getItem("gb-locale");
        if (stored) { lang = stored.toLowerCase().startsWith("pt") ? "pt" : "en"; }
        else { lang = (navigator.language || "en").toLowerCase().startsWith("pt") ? "pt" : "en"; }
    } catch (e) {   }

    function gt(key, en) { return window.gbT ? window.gbT(key, en) : en; }

    var L = {
        pt: {
            title: "Entrar — General Bots",
            subtitle: "Entre com a conta de administrador.",
            email: "E-mail",
            password: "Senha",
            submit: "Entrar",
            busy: "Entrando…",
            showPw: "Mostrar senha",
            hidePw: "Ocultar senha",
            errWrongCreds: "E-mail ou senha incorretos.",
            errTooMany: "Muitas tentativas. Aguarde %s segundos e tente novamente.",
            errNoServer: "Não foi possível conectar ao servidor.",
            errRetry: "Tentar novamente",
            errGeneric: "Não foi possível entrar. Verifique seus dados.",
            errNoToken: "O servidor não retornou um token de sessão."
        },
        en: {
            title: "Sign in — General Bots",
            subtitle: "Sign in with the administrator account.",
            email: "E-mail",
            password: "Password",
            submit: "Sign in",
            busy: "Signing in…",
            showPw: "Show password",
            hidePw: "Hide password",
            errWrongCreds: "Wrong e-mail or password.",
            errTooMany: "Too many attempts. Wait %s seconds and try again.",
            errNoServer: "Could not reach the server.",
            errRetry: "Try again",
            errGeneric: "Could not sign in. Check your credentials.",
            errNoToken: "The server did not return a session token."
        }
    };
    var t = L[lang] || L.pt;

    document.title = t.title;
    var subtitle = document.getElementById("loginSubtitle");
    if (subtitle) { subtitle.textContent = t.subtitle; }
    var labelEmail = document.getElementById("labelEmail");
    if (labelEmail) { labelEmail.textContent = t.email; }
    var labelPw = document.getElementById("labelPassword");
    if (labelPw) { labelPw.textContent = t.password; }
    var btnText = document.getElementById("loginBtnText");
    if (btnText) { btnText.textContent = t.submit; }
    var toggle = document.getElementById("pwToggle");
    if (toggle) { toggle.setAttribute("aria-label", t.showPw); }

    try {
        if (sessionStorage.getItem("gb-session-expired") === "1") {
            sessionStorage.removeItem("gb-session-expired");
            var expMsg = lang === "pt"
                ? "Sua sessão expirou. Entre novamente."
                : "Your session expired. Please sign in again.";
            if (subtitle) {
                subtitle.textContent = expMsg;
                subtitle.style.color = "var(--id-warn)";
            }
        }
    } catch (e) {   }

    function safeLoginTarget(raw) {
        if (!raw || typeof raw !== "string") return "";
        var value = raw.trim();
        if (!value || value.length > 2048) return "";
        if (/[\u0000-\u001f\u007f\\]/.test(value)) return "";
        try {
            var parsed = new URL(value, window.location.origin);
            if (parsed.protocol !== "http:" && parsed.protocol !== "https:") return "";
            if (parsed.origin !== window.location.origin) return "";
            if (parsed.username || parsed.password) return "";
            if (/(^|\/)(login|signup)(\/|\.html|$)/i.test(parsed.pathname)) return "";
            return parsed.pathname + parsed.search + parsed.hash;
        } catch (_) {
            return "";
        }
    }

    var params = new URLSearchParams(window.location.search);
    var explicitTarget = safeLoginTarget(params.get("return_to") || params.get("redirect") || "");
    var target = explicitTarget || "/suite/desktop.html";

    (function loadAccent() {
        var stored = null;
        try { stored = localStorage.getItem("gb-accent"); } catch (e) {   }
        if (stored && window.GBIdentity) {
            window.GBIdentity.apply(stored);
        }
        var url = (window.__GB_SERVER_ORIGIN__ || "") + "/api/product";
        fetch(url, { credentials: "same-origin" }).then(function (r) {
            return r.ok ? r.json() : null;
        }).then(function (p) {
            if (p && p.accent && window.GBIdentity && !stored) {
                window.GBIdentity.apply(p.accent);
            }
            var shellChoice = "";
            try { shellChoice = localStorage.getItem("gb-shell-override") || ""; } catch (e) {   }
            if (!explicitTarget && (shellChoice === "assistant" || shellChoice === "desktop")) {
                target = shellChoice === "assistant"
                    ? "/suite/assistant/assistant.html" : "/suite/desktop.html";
            } else if (p && p.shell === "assistant" && !explicitTarget) {
                target = "/suite/assistant/assistant.html";
            }
        }).catch(function () {   });
    })();

    function redirect(email, hopToken) {
        try {
            /* #3622 — the credential stays in the HttpOnly `gb-access-token`
             * cookie set by /api/auth/login. Never copy it into localStorage or
             * a URL query: scripts, extensions, logs and history could read it. */
            localStorage.removeItem("gb-access-token");
            localStorage.removeItem("gb-ws-token");
            try {
                sessionStorage.removeItem("gb-access-token");
                sessionStorage.removeItem("gb-ws-token");
            } catch (e) {   }
            localStorage.setItem("gb-user-data", JSON.stringify({
                id: email || "admin",
                name: (email || "admin").split("@")[0],
                email: email || ""
            }));
            sessionStorage.removeItem("gb-signed-out");
        } catch (e) {   }
        var destination = safeLoginTarget(target) || "/suite/desktop.html";
        if (hopToken) {
            /* Desktop password recovery returns its session through Tauri IPC,
             * not a Set-Cookie. The documented same-origin SSO hop sets the
             * cookie server-side and rewrites the URL before it becomes
             * history; the raw token is never stored client-side. */
            window.location.replace(
                "/api/auth/suite-sso?token=" + encodeURIComponent(hopToken) +
                "&redirect=" + encodeURIComponent(destination)
            );
            return;
        }
        window.location.replace(destination);
    }

    /* A cookie session needs no readable token: ask the server who the caller
     * is. This also replaces the old localStorage probe, which skipped the
     * cookie-only login entirely. */
    fetch("/api/auth/me", { credentials: "same-origin" })
        .then(function (r) { return r.ok ? r.json() : null; })
        .then(function (me) {
            if (me && !me.is_anonymous) { window.location.replace(target); }
        })
        .catch(function () {   });

    var pwInput = document.getElementById("login-password");
    var iconShow = document.getElementById("pwIconShow");
    var iconHide = document.getElementById("pwIconHide");
    if (toggle && pwInput) {
        toggle.addEventListener("click", function () {
            var hidden = pwInput.type === "password";
            pwInput.type = hidden ? "text" : "password";
            if (iconShow) { iconShow.style.display = hidden ? "none" : ""; }
            if (iconHide) { iconHide.style.display = hidden ? "" : "none"; }
            toggle.setAttribute("aria-label", hidden ? t.hidePw : t.showPw);
            pwInput.focus();
        });
    }

    var errEl = document.getElementById("login-error");
    function showError(html) {
        if (!errEl) { return; }
        errEl.innerHTML = html;
        errEl.style.display = "block";
    }
    function hideError() {
        if (!errEl) { return; }
        errEl.style.display = "none";
        errEl.innerHTML = "";
    }
    function esc(s) {
        return String(s).replace(/&/g, "&amp;").replace(/</g, "&lt;")
            .replace(/>/g, "&gt;").replace(/"/g, "&quot;");
    }

    var form = document.getElementById("login-form");
    var btn = document.getElementById("login-btn");
    var emailInput = document.getElementById("login-email");
    if (form) {
        /* Defense in depth for cached/old markup: never let the form fall
         * back to a native GET that places the password in the URL. */
        form.setAttribute("method", "post");
        if (!form.getAttribute("action")) form.setAttribute("action", "/suite/login.html");
        form.setAttribute("onsubmit", "return false");
    }

    /* #4145 — a phone can suspend the request when the keyboard dismisses or
     * the app is backgrounded. Without a deadline the button stayed disabled
     * and every later tap was a silent no-op. */
    var AUTH_TIMEOUT_MS = 20000;
    var busy = false;

    function postLogin(email, password) {
        var controller = typeof AbortController === "function" ? new AbortController() : null;
        var options = {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({ email: email, password: password })
        };
        var timer = 0;
        if (controller) {
            options.signal = controller.signal;
            timer = setTimeout(function () {
                try { controller.abort(); } catch (e) { /* already aborted */ }
            }, AUTH_TIMEOUT_MS);
        }
        function settled() {
            if (timer) { clearTimeout(timer); timer = 0; }
        }
        return fetch("/api/auth/login", options).then(function (response) {
            settled();
            return response;
        }, function (error) {
            settled();
            throw error;
        });
    }

    if (form) {
        form.addEventListener("submit", function (e) {
            e.preventDefault();
            hideError();
            /* A phone double tap fires submit twice; the first request owns the
             * button and the busy state. */
            if (busy) { return; }

            var email = emailInput ? emailInput.value.trim() : "";
            var password = pwInput ? pwInput.value : "";

            if (emailInput) { emailInput.classList.remove("gb-login-input-error"); }
            if (pwInput) { pwInput.classList.remove("gb-login-input-error"); }

            if (!email) {
                if (emailInput) { emailInput.classList.add("gb-login-input-error"); emailInput.focus(); }
                return;
            }
            if (!password) {
                if (pwInput) { pwInput.classList.add("gb-login-input-error"); pwInput.focus(); }
                return;
            }

            busy = true;
            if (btn) { btn.disabled = true; }
            if (btnText) { btnText.textContent = t.busy; }

            postLogin(email, password).then(function (response) {
                return response.text().then(function (text) {
                    var data = {};
                    try { data = JSON.parse(text); } catch (ex) { data = { error: text }; }
                    return { status: response.status, ok: response.ok, data: data };
                });
            }).then(function (result) {
                if (!result.ok) {
                    var status = result.status;
                    var data = result.data;
                    if (status === 401 || status === 403) {
                        showError(esc(t.errWrongCreds));
                        if (pwInput) { pwInput.classList.add("gb-login-input-error"); pwInput.focus(); pwInput.select(); }
                    } else if (status === 429) {
                        var wait = data.retry_after || data.wait || 30;
                        showError(esc(t.errTooMany.replace("%s", String(wait))));
                    } else {
                        showError(esc(t.errGeneric));
                    }
                    resetButton();
                    return;
                }
                var token = result.data.access_token || result.data.token;
                if (!token) {
                    showError(esc(t.errNoToken));
                    resetButton();
                    return;
                }
                redirect(result.data.email || email);
            }).catch(function () {
                showError(
                    esc(t.errNoServer) +
                    ' <a id="loginRetry">' + esc(t.errRetry) + '</a>'
                );
                var retryLink = document.getElementById("loginRetry");
                if (retryLink) {
                    retryLink.addEventListener("click", function () {
                        hideError();
                        resetButton();
                        if (emailInput) { emailInput.focus(); }
                    });
                }
                resetButton();
            });
        });
    }

    function resetButton() {
        busy = false;
        if (btn) { btn.disabled = false; }
        if (btnText) { btnText.textContent = t.submit; }
    }

    /* A bfcache restore must not leave the phone on a dead Sign In button. */
    window.addEventListener("pageshow", function () { hideError(); resetButton(); });

    var coarse = false;
    try { coarse = !!(window.matchMedia && window.matchMedia("(pointer: coarse)").matches); } catch (e) {   }
    /* On a phone the keyboard that opens on load covers the submit button and
     * the page cannot scroll it back into view; leave the focus to the tap. */
    if (emailInput && !coarse) { emailInput.focus(); }

    var tauri = window.__TAURI__ && window.__TAURI__.core;
    if (!form || !tauri || typeof tauri.invoke !== "function") { return; }
    var R = {
        pt: {
            link: "Esqueci minha senha", title: "Criar uma nova senha",
            note: "Isto troca a senha do administrador deste computador e encerra as outras sessões. Só funciona aqui, no aplicativo.",
            fresh: "Nova senha", again: "Confirme a nova senha",
            hint: "Pelo menos 8 caracteres, com letra maiúscula, letra minúscula, número e símbolo.",
            save: gt("login-recovery-save", "Save and sign in"),
            saving: gt("login-recovery-saving", "Saving…"),
            back: gt("login-recovery-back", "Back to sign in"),
            mismatch: "As duas senhas não são iguais.",
            password_too_short: "A nova senha precisa ter pelo menos 8 caracteres.",
            password_too_long: "A nova senha pode ter no máximo 128 caracteres.",
            password_needs_lowercase: "A nova senha precisa de uma letra minúscula.",
            password_needs_uppercase: "A nova senha precisa de uma letra maiúscula.",
            password_needs_digit: "A nova senha precisa de um número.",
            password_needs_symbol: "A nova senha precisa de um símbolo, como ! ou #.",
            recovery_unavailable: "Não foi possível falar com o assistente neste computador. Feche e abra o aplicativo e tente de novo.",
            recovery_refused: "A recuperação de senha só funciona pelo aplicativo, neste computador.",
            no_local_administrator: "Este computador não tem uma conta de administrador para recuperar.",
            password_not_saved: "Não foi possível salvar a nova senha.",
            failed: "Não foi possível trocar a senha. Tente de novo."
        },
        en: {
            link: "Forgot password", title: "Create a new password",
            note: "This replaces the password of this computer's administrator and signs out other sessions. It only works here, in the app.",
            fresh: "New password", again: "Confirm the new password",
            hint: "At least 8 characters, with an uppercase letter, a lowercase letter, a number and a symbol.",
            save: "Save and sign in", saving: "Saving…", back: "Back to sign in",
            mismatch: "The two passwords are not the same.",
            password_too_short: "The new password needs at least 8 characters.",
            password_too_long: "The new password can have at most 128 characters.",
            password_needs_lowercase: "The new password needs a lowercase letter.",
            password_needs_uppercase: "The new password needs an uppercase letter.",
            password_needs_digit: "The new password needs a number.",
            password_needs_symbol: "The new password needs a symbol, such as ! or #.",
            recovery_unavailable: "Could not reach the assistant on this computer. Close and reopen the app, then try again.",
            recovery_refused: "Password recovery only works from the app, on this computer.",
            no_local_administrator: "This computer has no administrator account to recover.",
            password_not_saved: "The new password could not be saved.",
            failed: "Could not change the password. Try again."
        }
    };
    var r = R[lang] || R.pt;
    var forgot = document.createElement("button");
    forgot.type = "button";
    forgot.className = "gb-login-forgot";
    forgot.textContent = r.link;
    form.appendChild(forgot);
    var box = document.createElement("form");
    box.className = "gb-login-recovery";
    box.method = "post";
    box.action = "/suite/login.html";
    box.onsubmit = function () { return false; };
    box.noValidate = true;
    box.hidden = true;
    box.innerHTML = '<p class="gb-login-recovery-title">' + esc(r.title) + '</p>' +
        '<p class="gb-login-note">' + esc(r.note) + '</p>' +
        '<div class="gb-login-field"><label for="recovery-new">' + esc(r.fresh) + '</label>' +
        '<input id="recovery-new" type="password" autocomplete="new-password" aria-describedby="recovery-hint" required /></div>' +
        '<div class="gb-login-field"><label for="recovery-again">' + esc(r.again) + '</label>' +
        '<input id="recovery-again" type="password" autocomplete="new-password" required /></div>' +
        '<label class="gb-login-reveal"><input type="checkbox" id="recovery-reveal" /> ' + esc(t.showPw) + '</label>' +
        '<p class="gb-login-note" id="recovery-hint">' + esc(r.hint) + '</p>' +
        '<button type="submit" class="gb-login-submit" id="recovery-save">' + esc(r.save) + '</button>' +
        '<div class="gb-login-error" id="recovery-error" role="alert" aria-live="polite"></div>' +
        '<button type="button" class="gb-login-forgot" id="recovery-back">' + esc(r.back) + '</button>';
    form.parentNode.insertBefore(box, form.nextSibling);
    var fresh = box.querySelector("#recovery-new");
    var again = box.querySelector("#recovery-again");
    var save = box.querySelector("#recovery-save");
    var recErr = box.querySelector("#recovery-error");
    function recoveryError(text) {
        recErr.textContent = text;
        recErr.style.display = text ? "block" : "none";
    }
    function showRecovery(open) {
        form.hidden = open;
        box.hidden = !open;
        recoveryError("");
        (open ? fresh : emailInput || forgot).focus();
    }
    forgot.addEventListener("click", function () { showRecovery(true); });
    box.querySelector("#recovery-back").addEventListener("click", function () { showRecovery(false); });
    box.querySelector("#recovery-reveal").addEventListener("change", function (e) {
        fresh.type = again.type = e.target.checked ? "text" : "password";
    });
    box.addEventListener("submit", function (e) {
        e.preventDefault();
        recoveryError("");
        if (fresh.value !== again.value) { recoveryError(r.mismatch); again.focus(); return; }
        save.disabled = true;
        save.textContent = r.saving;
        tauri.invoke("local_password_reset", { newPassword: fresh.value }).then(function (result) {
            redirect(result.email || "", result.access_token || "");
        }).catch(function (code) {
            if (String(code) === "recovery_cancelled") { recoveryError(""); }
            else { recoveryError(r[String(code)] || r.failed); }
            save.disabled = false;
            save.textContent = r.save;
            fresh.focus();
        });
    });
})();
