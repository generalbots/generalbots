"use strict";

// #3235 — the "Connect securely" forms live beside the field list so neither
// file passes the 450-line limit. `03_details_fields.js` renders what a provider
// declares (label, required/secret); this module turns the same field list into
// the two ways a connection is created: the OAuth consent flow and the
// Vault-backed form that posts the values to the connection endpoint.
//
// Field helpers and the OAuth form both need the `detailsHelpers` exports the
// first module publishes, so nothing is duplicated here.

(function (namespace) {
    function t(key, fallback, params) {
        if (typeof window.gbT === "function") return window.gbT(key, fallback, params);
        if (!params) return fallback;
        return fallback.replace(/\{\s*\$(\w+)\s*\}/g, function (token, name) {
            return Object.prototype.hasOwnProperty.call(params, name) ? String(params[name]) : token;
        });
    }

    function helpers() {
        return namespace.detailsHelpers;
    }

    function authKindFor(provider) {
        var method = String(provider.auth.method || "").toLowerCase();
        return namespace.allowedAuthKinds.indexOf(method) !== -1 ? method : "";
    }

    function connectInputs(provider, uid) {
        return helpers().fieldSource(provider).map(function (field) { return helpers().normalizeField(field, provider); })
            .map(function (field, index) {
                var type = field.secret ? "password" : "text";
                var inputId = uid + "-connect-" + index;
                var errorId = inputId + "-error";
                return '<label class="integrations-field"><span class="integrations-field-label"><span>' + namespace.escapeHtml(field.label) + '</span>' +
                    '<span class="integrations-field-meta">' + helpers().fieldMetadata(field) + '</span></span>' +
                    '<input type="' + type + '" id="' + namespace.escapeHtml(inputId) + '" name="' + namespace.escapeHtml(field.key) + '"' +
                    (field.required ? " required" : "") + ' autocomplete="' + (field.secret ? "new-password" : "off") + '"' +
                    ' placeholder="' + namespace.escapeHtml(helpers().fieldPlaceholder(field)) + '"' +
                    ' aria-label="' + namespace.escapeHtml(helpers().fieldAriaLabel(field)) + '"' +
                    ' aria-describedby="' + namespace.escapeHtml(errorId) + '"' +
                    ' data-connect-input="true">' +
                    '<span class="integrations-field-error" id="' + namespace.escapeHtml(errorId) + '" data-field-error="' + namespace.escapeHtml(field.key) + '" hidden></span>' +
                    (field.description ? '<span class="integrations-field-help">' + namespace.escapeHtml(field.description) + '</span>' : '') + '</label>';
            }).join("");
    }

    function vaultPickerMarkup(uid) {
        var selectId = uid + "-vault-item";
        return '<!--vault-picker--><div class="integrations-vault-picker" data-vault-picker-block>' +
            '<label class="integrations-field"><span class="integrations-field-label"><span>' +
            namespace.escapeHtml(t("integrations-vault-picker-label", "Credential source")) + '</span>' +
            '<span class="integrations-field-meta"><span>' +
            namespace.escapeHtml(t("integrations-vault-credential-label", "Vault credential")) + '</span></span></span>' +
            '<select id="' + namespace.escapeHtml(selectId) + '" name="vault_item_id" data-vault-item-picker aria-describedby="' +
            namespace.escapeHtml(selectId + "-status") + '">' +
            '<option value="">' + namespace.escapeHtml(t("integrations-vault-picker-new", "Create a new Vault credential")) + '</option>' +
            '</select></label>' +
            '<p class="integrations-field-help" data-vault-picker-status id="' + namespace.escapeHtml(selectId + "-status") +
            '" role="status" aria-live="polite">' +
            namespace.escapeHtml(t("integrations-vault-picker-loading", "Loading Vault credentials…")) + '</p>' +
            '<p class="integrations-field-help">' +
            namespace.escapeHtml(t("integrations-vault-picker-note", "The connection references the Vault item and never copies the secret into its configuration.")) +
            '</p></div><!--/vault-picker-->';
    }

    function credentialForm(provider, uid, heading, note) {
        return '<section class="integrations-detail-section"><div class="integrations-detail-section-head"><h4>' +
            namespace.escapeHtml(heading) + '</h4><span>Vault-backed</span></div>' +
            '<form class="integrations-connect-form" method="post" data-connect-form novalidate>' +
            '<label class="integrations-connect-field"><span>' + namespace.escapeHtml(t("integrations-visibility-label", "Visibility")) + '</span>' +
            '<select name="visibility" data-visibility>' +
            '<option value="private">Only me (private)</option>' +
            '<option value="branch">Everyone in this branch workspace</option>' +
            '</select></label>'+
            '<p class="integrations-connect-help">' + namespace.escapeHtml(note) + '</p>' +
            vaultPickerMarkup(uid) +
            '<label class="integrations-field"><span class="integrations-field-label"><span>Display name</span>' +
            '<span class="integrations-field-meta"><span>' + namespace.escapeHtml(t("integrations-field-required", "Required")) + '</span></span></span>' +
            '<input type="text" id="' + namespace.escapeHtml(uid + "-connect-display-name") + '" name="display_name" required maxlength="255" autocomplete="off" value="' +
            namespace.escapeHtml(provider.name + " connection") + '" aria-label="Display name, required" aria-describedby="' + namespace.escapeHtml(uid + "-connect-display-name-error") + '" data-connect-input="true">' +
            '<span class="integrations-field-error" id="' + namespace.escapeHtml(uid + "-connect-display-name-error") + '" data-field-error="display_name" hidden></span></label>' +
            '<div data-credential-inputs>' + connectInputs(provider, uid) + '</div>' +
            '<p class="integrations-field-help" data-vault-mode-note><!--vault-mode-note-->' +
            namespace.escapeHtml(t("integrations-vault-create-note", "Creating a new Vault credential stores the secret in Vault first and links it to this connection.")) +
            '<!--/vault-mode-note--></p>' +
            '<p class="integrations-inline-progress" data-connect-progress hidden role="status">Storing credentials...</p>' +
            '<p class="integrations-inline-error" data-connect-error hidden role="alert"></p>' +
            '<p class="integrations-connect-success" data-connect-success hidden role="status"></p>' +
            '<div class="integrations-connect-actions">' +
            '<button class="integrations-button" type="submit" data-action="connect-provider">Connect</button>' +
            '<button class="integrations-button integrations-button-subtle" type="button" data-action="cancel-connect">Cancel</button>' +
            '</div></form></section>';
    }

    function selectedVaultItemId(form) {
        if (!form || typeof form.querySelector !== "function") return "";
        var picker = form.querySelector("[data-vault-item-picker]");
        var id = picker ? String(picker.value || "").trim() : "";
        return usableVaultItems().some(function (item) { return item.id === id; }) ? id : "";
    }

    function selectedVaultItem(form) {
        var selectedId = selectedVaultItemId(form);
        if (!selectedId) return null;
        var cache = namespace.vaultCredentials || {};
        var items = Array.isArray(cache.items) ? cache.items : [];
        return items.find(function (item) { return item && String(item.id || "") === selectedId; }) || null;
    }

    function syncCredentialMode(form) {
        if (!form || typeof form.querySelector !== "function") return;
        var existing = selectedVaultItemId(form);
        var wrapper = form.querySelector("[data-credential-inputs]");
        if (wrapper) {
            wrapper.hidden = !!existing;
            var fields = wrapper.querySelectorAll ? wrapper.querySelectorAll("input, textarea, select") : [];
            Array.prototype.forEach.call(fields, function (field) {
                if (field) field.disabled = !!existing;
            });
        }
        var note = form.querySelector("[data-vault-mode-note]");
        if (note) {
            var item = selectedVaultItem(form);
            var name = item ? item.name : existing;
            note.textContent = existing
                ? t("integrations-vault-picker-retained",
                    "Revoking the connection keeps the Vault credential for reuse and rotation. Selected item: { $name }",
                    { name: name || existing })
                : t("integrations-vault-create-note",
                    "Creating a new Vault credential stores the secret in Vault first and links it to this connection.");
        }
    }

    function usableVaultItems() {
        var cache = namespace.vaultCredentials || {};
        var items = Array.isArray(cache.items) ? cache.items : [];
        return items.filter(function (item) {
            return item && typeof item.id === "string" && item.id && item.secret_present === true && item.can_reveal === true;
        });
    }

    function updatePickerStatus(form) {
        if (!form || typeof form.querySelector !== "function") return;
        var statusNode = form.querySelector("[data-vault-picker-status]");
        if (!statusNode) return;
        var cache = namespace.vaultCredentials || {};
        var text = "";
        if (cache.loading) {
            text = t("integrations-vault-picker-loading", "Loading Vault credentials…");
        } else if (cache.error) {
            text = t("integrations-vault-picker-unavailable",
                "Vault credentials could not be listed. You can still create a new one.");
        } else if (!usableVaultItems().length) {
            text = t("integrations-vault-picker-empty",
                "No Vault credential with a secret is available yet. Create a new one below.");
        } else {
            var selectedId = selectedVaultItemId(form);
            if (selectedId) {
                var item = selectedVaultItem(form);
                text = t("integrations-vault-picker-selected", "Selected Vault credential: { $name }", {
                    name: item && item.name ? item.name : selectedId
                });
            }
        }
        statusNode.textContent = text;
    }

    function updatePickerOptions() {
        if (typeof document === "undefined" || typeof document.querySelectorAll !== "function") return;
        var cache = namespace.vaultCredentials || {};
        var pickers = document.querySelectorAll("[data-vault-item-picker]");
        Array.prototype.forEach.call(pickers, function (picker) {
            if (!picker) return;
            var current = String(picker.value || "");
            var options = '<option value="">' +
                namespace.escapeHtml(t("integrations-vault-picker-new", "Create a new Vault credential")) + '</option>';
            var usable = usableVaultItems();
            if (!cache.loading && !cache.error) {
                usable.forEach(function (item) {
                    var version = Number(item.credential_version);
                    var suffix = Number.isFinite(version) && version > 0 ? " · v" + version : "";
                    var category = item.category ? " · " + namespace.text(item.category, "") : "";
                    var label = namespace.text(item.name, item.id) + category + suffix;
                    options += '<option value="' + namespace.escapeHtml(item.id) + '">' +
                        namespace.escapeHtml(label) + '</option>';
                });
            }
            picker.innerHTML = options;
            var stillPresent = false;
            Array.prototype.forEach.call(picker.options || [], function (option) {
                if (option && option.value === current && current) stillPresent = true;
            });
            picker.value = stillPresent ? current : "";
            var form = picker.closest && typeof picker.closest === "function"
                ? picker.closest("[data-connect-form]") : null;
            syncCredentialMode(form);
            updatePickerStatus(form);
        });
    }

    function loadVaultCredentials() {
        namespace.vaultCredentials = namespace.vaultCredentials || {
            items: [], loaded: false, loading: false, error: false, promise: null
        };
        var cache = namespace.vaultCredentials;
        if (cache.loading && cache.promise) return cache.promise;
        cache.loading = true;
        cache.error = false;
        updatePickerOptions();
        var request;
        if (typeof namespace.fetchJson === "function") {
            request = namespace.fetchJson("/api/vault/items?limit=200");
        } else {
            request = Promise.reject(new Error("Vault credentials request is unavailable"));
        }
        cache.promise = request.then(function (payload) {
            cache.items = payload && Array.isArray(payload.items) ? payload.items : [];
            cache.loaded = true;
            cache.loading = false;
            cache.error = false;
            updatePickerOptions();
            return cache.items;
        }).catch(function () {
            cache.items = [];
            cache.loaded = false;
            cache.loading = false;
            cache.error = true;
            updatePickerOptions();
            return [];
        });
        return cache.promise;
    }

    function refreshVaultPickers() {
        if (typeof document === "undefined" || typeof document.querySelectorAll !== "function") return;
        updatePickerOptions();
        loadVaultCredentials();
    }

    function stripVaultPicker(html) {
        var markers = [["<!--vault-picker-->", "<!--/vault-picker-->"],
            ["<!--vault-mode-note-->", "<!--/vault-mode-note-->"]];
        var output = String(html || "");
        markers.forEach(function (pair) {
            var start = output.indexOf(pair[0]);
            var end = output.indexOf(pair[1]);
            if (start !== -1 && end > start) {
                output = output.slice(0, start) + output.slice(end + pair[1].length);
            }
        });
        return output;
    }

    function scheduleVaultPickerRefresh() {
        if (typeof window === "undefined") return;
        if (typeof window.setTimeout === "function") {
            window.setTimeout(refreshVaultPickers, 0);
        } else {
            refreshVaultPickers();
        }
    }

    function bindVaultPickerEvents() {
        if (typeof document === "undefined" || typeof document.addEventListener !== "function") return;
        if (namespace.__vaultPickerBound) return;
        namespace.__vaultPickerBound = true;
        document.addEventListener("change", function (event) {
            var target = event && event.target ? event.target : null;
            if (!target || typeof target.matches !== "function" || !target.matches("[data-vault-item-picker]")) return;
            var form = target.closest && typeof target.closest === "function"
                ? target.closest("[data-connect-form]") : null;
            syncCredentialMode(form);
            updatePickerStatus(form);
        });
    }
    bindVaultPickerEvents();

    function connectNote(providerId) {
        var notes = {
            threads: ["integrations-threads-connect-note", "Connect Threads through a Meta app with the Threads API use case and the threads_basic and threads_content_publish scopes. Authorizing tokens stay in the Vault and are never written to bot configuration."],
            linkedin_organic: ["integrations-linkedin-organic-connect-note", "Connect with a LinkedIn OAuth 2.0 access token and optional member or organization page selectors. Tokens stay in the Vault; member and organization ids are non-secret target selectors."],
            google_business_profile: ["integrations-google-business-connect-note", "Connect with Google OAuth using the dedicated business.manage scope. Access and refresh tokens stay in the Vault; after connecting, choose the Business Profile account and location."],
            reddit: ["integrations-reddit-connect-note", "Connect Reddit with OAuth or a Vault-stored token. A descriptive User-Agent is sent with every request, and tokens never enter bot configuration."],
            bluesky: ["integrations-bluesky-connect-note", "Connect with your Bluesky handle and a dedicated app password. Both stay in the Vault and are never written to bot configuration."],
            discord: ["integrations-discord-connect-note", "Connect with a Discord channel webhook URL or a bot token. Both stay in the Vault; after connecting a bot, use the channel picker to choose an authorized text or announcement channel."],
            telegram: ["integrations-telegram-connect-note", "Connect with a Telegram bot token from @BotFather. The token (and optional webhook secret) stay in the Vault; after connecting, discover and select the channel or group where the bot can post."],
            mastodon: ["integrations-mastodon-connect-note", "Connect a public HTTPS Mastodon instance with an access token that has read:accounts, read:statuses, write:media and write:statuses. The token stays in the Vault and is bound to that instance host."]
        };
        return notes[providerId] || null;
    }

    function connectNoteText(providerId, fallback) {
        var note = connectNote(providerId);
        if (!note) return fallback;
        return t(note[0], note[1]);
    }

    function connectNoteHtml(providerId, fallback) {
        var note = connectNote(providerId);
        if (!note) return "";
        return '<p class="integrations-connect-help" data-i18n="' + note[0] + '">' +
            namespace.escapeHtml(t(note[0], note[1])) + '</p>';
    }

    function oauthSection(provider, botId) {
        var startUrl = "/api/bots/" + encodeURIComponent(botId) +
            "/integrations/oauth/" + encodeURIComponent(provider.id) + "/start?return_to=/integrations";
        var origin = (window.location && window.location.origin) || "";
        var redirectUri = origin + "/api/integrations/oauth/" + encodeURIComponent(provider.id) + "/callback";
        var providerId = String(provider.id || "").toLowerCase();
        var providerNote = connectNoteHtml(providerId, "");
        return '<section class="integrations-detail-section"><div class="integrations-detail-section-head"><h4>Connect securely</h4>' +
            '<span>OAuth 2.0</span></div>' +
            '<p class="integrations-connect-help">Authorization happens on the provider consent screen; the exchanged token is written to the server-side vault and never displayed again.</p>' +
            providerNote +
            '<a class="integrations-button" data-oauth-start href="' + namespace.escapeHtml(startUrl) + '">Authorize ' +
            namespace.escapeHtml(provider.name || provider.id) + '</a>' +
            '<details class="integrations-oauth-setup"><summary>App configuration (only without a managed app)</summary>' +
            '<p class="integrations-connect-help">A packaged desktop ships a managed public client, so Authorize works as-is. Self-hosted installations register one app at the provider console with this redirect URI and paste its client id here; no client secret is needed because the flow uses PKCE.</p>' +
            '<p class="integrations-connect-help"><code data-oauth-redirect>' + namespace.escapeHtml(redirectUri) + '</code></p>' +
            '<form class="integrations-connect-form" method="post" data-oauth-client-form>' +
            '<label class="integrations-field"><span class="integrations-field-label"><span>Client ID</span></span>' +
            '<input type="text" name="oauth_client_id" required autocomplete="off" aria-label="OAuth client id"></label>' +
            '<label class="integrations-field"><span class="integrations-field-label"><span>Client secret</span>' +
            '<span class="integrations-field-meta"><span>Optional for public clients</span></span></span>' +
            '<input type="password" name="oauth_client_secret" autocomplete="new-password" aria-label="OAuth client secret"></label>' +
            '<p class="integrations-inline-progress" data-oauth-progress hidden role="status">Saving client…</p>' +
            '<p class="integrations-inline-error" data-oauth-error hidden role="alert"></p>' +
            '<p class="integrations-connect-success" data-oauth-success hidden role="status"></p>' +
            '<div class="integrations-connect-actions"><button class="integrations-button" type="submit" data-action="save-oauth-client">Save app configuration</button></div>' +
            '</form></details>' +
            '</section>';
    }

    /// #3235 — a provider may offer both paths: the OAuth consent flow (the
    /// managed app exchanges the token) and the same credential set entered by
    /// hand. Instagram declares the access token, page id and account id as
    /// fields, so the workspace can paste them when no OAuth app exists; every
    /// field is rendered with its label and required/secret markers.
    function renderConnectSection(provider, uid) {
        var authKind = authKindFor(provider);
        var botId = (namespace.context && namespace.context.botId) || "";
        var fields = connectInputs(provider, uid);
        var completion = function (html) {
            if (html) scheduleVaultPickerRefresh();
            return html;
        };
        if (authKind === "oauth2") {
            var usesHostedOAuth = String(provider.id || "").trim().toLowerCase() !== "pluggy";
            var oauth = botId && usesHostedOAuth ? oauthSection(provider, botId) : "";
            if (!fields) {
                return oauth || null;
            }
            return completion(oauth + credentialForm(
                provider,
                uid,
                t("integrations-connect-manual-title", "Or paste the credentials"),
                t("integrations-connect-manual-desc", "A workspace without a managed OAuth app can store the same credential set by hand; secrets are written to the connection vault.")
            ));
        }
        if (!authKind || !fields) {
            return null;
        }
        var defaultNote = "Values travel once over an authenticated request; secret keys are written to the server-side vault and never displayed again.";
        var providerId = String(provider.id || "").toLowerCase();
        var note = connectNoteText(providerId, defaultNote);
        return completion(credentialForm(provider, uid, t("integrations-connect-secure-title", "Connect securely"), note));
    }


    namespace.detailsHelpers = namespace.detailsHelpers || {};
    namespace.detailsHelpers.authKindFor = authKindFor;
    namespace.detailsHelpers.connectInputs = connectInputs;
    namespace.detailsHelpers.credentialForm = credentialForm;
    namespace.detailsHelpers.renderConnectSection = renderConnectSection;
    namespace.detailsHelpers.vaultPickerMarkup = vaultPickerMarkup;
    namespace.detailsHelpers.selectedVaultItemId = selectedVaultItemId;
    namespace.detailsHelpers.syncCredentialMode = syncCredentialMode;
    namespace.detailsHelpers.updatePickerOptions = updatePickerOptions;
    namespace.detailsHelpers.loadVaultCredentials = loadVaultCredentials;
    namespace.detailsHelpers.refreshVaultPickers = refreshVaultPickers;
    namespace.detailsHelpers.stripVaultPicker = stripVaultPicker;
})(window.GBIntegrationsCatalog = window.GBIntegrationsCatalog || {});
