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
        return typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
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
            '<label class="integrations-field"><span class="integrations-field-label"><span>Display name</span>' +
            '<span class="integrations-field-meta"><span>' + namespace.escapeHtml(t("integrations-field-required", "Required")) + '</span></span></span>' +
            '<input type="text" id="' + namespace.escapeHtml(uid + "-connect-display-name") + '" name="display_name" required maxlength="255" autocomplete="off" value="' +
            namespace.escapeHtml(provider.name + " connection") + '" aria-label="Display name, required" aria-describedby="' + namespace.escapeHtml(uid + "-connect-display-name-error") + '" data-connect-input="true">' +
            '<span class="integrations-field-error" id="' + namespace.escapeHtml(uid + "-connect-display-name-error") + '" data-field-error="display_name" hidden></span></label>' +
            connectInputs(provider, uid) +
            '<p class="integrations-inline-progress" data-connect-progress hidden role="status">Storing credentials...</p>' +
            '<p class="integrations-inline-error" data-connect-error hidden role="alert"></p>' +
            '<p class="integrations-connect-success" data-connect-success hidden role="status"></p>' +
            '<div class="integrations-connect-actions">' +
            '<button class="integrations-button" type="submit" data-action="connect-provider">Connect</button>' +
            '<button class="integrations-button integrations-button-subtle" type="button" data-action="cancel-connect">Cancel</button>' +
            '</div></form></section>';
    }

    function oauthSection(provider, botId) {
        var startUrl = "/api/bots/" + encodeURIComponent(botId) +
            "/integrations/oauth/" + encodeURIComponent(provider.id) + "/start?return_to=/integrations";
        var origin = (window.location && window.location.origin) || "";
        var redirectUri = origin + "/api/integrations/oauth/" + encodeURIComponent(provider.id) + "/callback";
        var providerNote = String(provider.id || "").toLowerCase() === "threads"
            ? '<p class="integrations-connect-help" data-i18n="integrations-threads-connect-note">' +
              namespace.escapeHtml(t("integrations-threads-connect-note", "Connect Threads through a Meta app with the Threads API use case and the threads_basic and threads_content_publish scopes. Authorizing tokens stay in the Vault and are never written to bot configuration.")) +
              '</p>'
            : "";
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
        if (authKind === "oauth2") {
            var usesHostedOAuth = String(provider.id || "").trim().toLowerCase() !== "pluggy";
            var oauth = botId && usesHostedOAuth ? oauthSection(provider, botId) : "";
            if (!fields) {
                return oauth || null;
            }
            return oauth + credentialForm(
                provider,
                uid,
                t("integrations-connect-manual-title", "Or paste the credentials"),
                t("integrations-connect-manual-desc", "A workspace without a managed OAuth app can store the same credential set by hand; secrets are written to the connection vault.")
            );
        }
        if (!authKind || !fields) {
            return null;
        }
        var defaultNote = "Values travel once over an authenticated request; secret keys are written to the server-side vault and never displayed again.";
        var providerId = String(provider.id || "").toLowerCase();
        var note = providerId === "bluesky"
            ? t("integrations-bluesky-connect-note", "Connect with your Bluesky handle and a dedicated app password. Both stay in the Vault and are never written to bot configuration.")
            : (providerId === "discord"
                ? t("integrations-discord-connect-note", "Connect with a Discord channel webhook URL or a bot token. Both stay in the Vault; after connecting a bot, use the channel picker to choose an authorized text or announcement channel.")
                : (providerId === "telegram"
                    ? t("integrations-telegram-connect-note", "Connect with a Telegram bot token from @BotFather. The token (and optional webhook secret) stay in the Vault; after connecting, discover and select the channel or group where the bot can post.")
                    : (providerId === "mastodon"
                        ? t("integrations-mastodon-connect-note", "Connect a public HTTPS Mastodon instance with an access token that has read:accounts, read:statuses, write:media and write:statuses. The token stays in the Vault and is bound to that instance host.")
                        : defaultNote)));
        return credentialForm(provider, uid, "Connect securely", note);
    }


    namespace.detailsHelpers = namespace.detailsHelpers || {};
    namespace.detailsHelpers.authKindFor = authKindFor;
    namespace.detailsHelpers.connectInputs = connectInputs;
    namespace.detailsHelpers.credentialForm = credentialForm;
    namespace.detailsHelpers.renderConnectSection = renderConnectSection;
})(window.GBIntegrationsCatalog = window.GBIntegrationsCatalog || {});
