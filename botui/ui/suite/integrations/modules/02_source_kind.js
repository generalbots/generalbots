"use strict";

(function (namespace) {
    namespace.providersUrl = "/api/apps/integrations/providers";

    namespace.sourceKind = function (value) {
        var kind = String(value === null || value === undefined ? "" : value).trim().toLowerCase();
        if (kind === "seeded:hardcoded" || kind === "seeded" || kind === "hardcoded" || kind === "seed") {
            return "seeded:hardcoded";
        }
        if (kind === "operator" || kind === "seeded:operator") {
            return "operator";
        }
        if (kind === "community" || kind === "seeded:community") {
            return "community";
        }
        return kind || "seeded:hardcoded";
    };

    namespace.installSourceEnrichment = function () {
        if (namespace.sourceEnrichmentInstalled === true) {
            return;
        }
        namespace.sourceEnrichmentInstalled = true;

        var normalizeProvider = namespace.normalizeProvider;
        namespace.normalizeProvider = function (provider) {
            var normalized = normalizeProvider(provider);
            var source = provider && typeof provider === "object" ? provider : {};
            normalized.source = namespace.sourceKind(source.source || source.provenance);
            normalized.actions = Array.isArray(normalized.actions) ? normalized.actions.map(function (action) {
                return Object.assign({}, action, { source: namespace.sourceKind(action.source || action.provenance) });
            }) : [];
            return normalized;
        };

        var createState = namespace.createState;
        namespace.createState = function (root) {
            var state = createState(root);
            state.providerSourceStatus = "idle";
            state.providerSourceRequest = 0;
            state.providerDefinitions = [];
            state.providerSourceEditable = false;
            state.providerSourceMessage = "";
            state.editingProviderId = "";
            state.editingProviderOriginal = null;
            return state;
        };
    };
})(window.GBIntegrationsCatalog = window.GBIntegrationsCatalog || {});
