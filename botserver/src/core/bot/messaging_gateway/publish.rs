//! The published capability matrix (#3094).
//!
//! Two things get published: what each platform can do (the platform facts),
//! and what a bot actually gets on it (the platform facts intersected with the
//! adapter compiled in and the credentials in Vault). The second is derived
//! from the same function the delivery planner calls, so the published matrix
//! can never outrun the behaviour it describes.
//!
//! Nothing published here is a secret: credential *field names* are listed,
//! credential values are never read for publication.

use botlib::i18n::Locale;
use serde_json::{json, Value};

use super::capabilities::Capability;
use super::platform::{
    AdapterKind, CapabilityEntry, ConnectionState, PlatformMatrixRow, PlatformProfile,
};
use super::roster;

/// One published row, with the effective result for one bot.
pub fn row(
    profile: &'static PlatformProfile,
    connection: ConnectionState,
    locale: &Locale,
) -> PlatformMatrixRow {
    let effective = super::platform::EffectiveProfile::resolve(profile, connection);
    let name = profile.localized_name(locale);
    let capabilities = Capability::ALL
        .into_iter()
        .map(|capability| CapabilityEntry {
            capability: capability.as_str().to_string(),
            label_key: capability.label_key().to_string(),
            support: effective.capabilities.get(capability),
            degradation_key: capability.degradation().to_string(),
        })
        .collect();

    let delivery = profile.delivery_path();
    let delivery_label = if super::adapter_compiled(profile) {
        delivery.label()
    } else {
        "unavailable".to_string()
    };

    PlatformMatrixRow {
        platform: profile.id.to_string(),
        name,
        transport: profile.transport,
        adapter: profile.adapter,
        end_to_end: profile.answers_turns() && super::adapter_compiled(profile),
        delivery: delivery_label,
        connection,
        capabilities,
        limits: effective.limits,
        credential_fields: profile
            .credential_fields
            .iter()
            .map(|field| (*field).to_string())
            .collect(),
    }
}

/// The whole published matrix, for one connection resolver.
///
/// `connection` is how the caller decides, per platform, whether the bot behind
/// the request actually has an adapter and credentials: the gateway passes a
/// resolver that reads Vault, a documentation surface passes a resolver that
/// reports the build's own state.
pub fn matrix(
    connection: &dyn Fn(&'static PlatformProfile) -> ConnectionState,
    locale: &Locale,
) -> Value {
    let rows: Vec<Value> = roster::PLATFORMS
        .iter()
        .map(|profile| json!(row(profile, connection(profile), locale)))
        .collect();
    let pending: Vec<Value> = roster::PENDING_PLATFORMS
        .iter()
        .map(|profile| {
            json!({
                "platform": profile.id,
                "name": profile.localized_name(locale),
                "transport": profile.transport,
                "delivery": profile.delivery_path().label(),
                "credential_fields": profile.credential_fields,
            })
        })
        .collect();

    json!({
        "platforms": rows,
        "pending": pending,
        "summary": summary(),
        "columns": columns(),
        "credentials": credentials(),
    })
}

/// Where an operator writes a channel credential: the bot's Vault entry, with
/// the credential on the adapter's own key. The published document says how to
/// connect a channel, not only what it can do, and no value is ever published.
pub fn credentials() -> Value {
    json!({
        "vault_path": super::credentials::VAULT_PATH_PATTERN,
        "key": "the credential_fields entry, verbatim",
    })
}

/// One published row, by channel id, for the same connection resolver
/// [`matrix`] uses. `None` when the roster does not know the channel.
pub fn platform_row(
    id: &str,
    connection: &dyn Fn(&'static PlatformProfile) -> ConnectionState,
    locale: &Locale,
) -> Option<Value> {
    let profile = roster::platform(id)?;
    Some(json!(row(profile, connection(profile), locale)))
}

/// The published column list, so a UI renders the matrix in the same order the
/// gateway plans in.
pub fn columns() -> Value {
    json!(Capability::ALL
        .into_iter()
        .map(|capability| json!({
            "capability": capability.as_str(),
            "label_key": capability.label_key(),
            "degradation_key": capability.degradation(),
        }))
        .collect::<Vec<Value>>())
}

/// Counts of the roster, so the published matrix states its own breadth.
///
/// Three numbers, because they answer three different questions and the
/// gateway must not blur them: `platforms_deliverable` is what the matrix
/// publishes, `platforms_end_to_end` is the subset whose answer path runs the
/// bot pipeline today, and `platforms_pending` is what the build does not
/// deliver at all. `platforms_documented` is the deliverable set — the roster
/// documents no row the matrix cannot describe.
pub fn summary() -> Value {
    let deliverable = roster::deliverable_platforms().count();
    let pending = roster::pending_platforms().count();
    let end_to_end = roster::deliverable_platforms()
        .filter(|profile| profile.answers_turns())
        .count();
    let generic = roster::deliverable_platforms()
        .filter(|profile| matches!(profile.adapter, AdapterKind::Generic))
        .count();
    let feature = roster::deliverable_platforms()
        .filter(|profile| matches!(profile.adapter, AdapterKind::Feature(_)))
        .count();
    let builtin = roster::deliverable_platforms()
        .filter(|profile| matches!(profile.adapter, AdapterKind::BuiltIn))
        .count();

    json!({
        "platforms_documented": deliverable,
        "platforms_deliverable": deliverable,
        "platforms_end_to_end": end_to_end,
        "platforms_pending": pending,
        "platforms_total": deliverable + pending,
        "adapters_built_in": builtin,
        "adapters_feature_gated": feature,
        "adapters_generic": generic,
        "capabilities_per_platform": Capability::ALL.len(),
    })
}

#[cfg(test)]
mod tests {
    use botlib::i18n::Locale;

    use super::super::capabilities::{Capability, Support};
    use super::super::platform::{ConnectionState, PlatformProfile};
    use super::super::roster;
    use super::{credentials, matrix, platform_row, row, summary};

    fn locale() -> Locale {
        Locale::new("en").unwrap_or_default()
    }

    #[test]
    fn the_published_matrix_covers_every_documented_platform() {
        let published = matrix(&|_| ConnectionState::Ready, &locale());
        let platforms = published["platforms"].as_array().expect("rows");
        assert_eq!(platforms.len(), roster::PLATFORMS.len());
        assert!(
            platforms.len() >= 19,
            "the gateway documents at least 19 platforms, found {}",
            platforms.len()
        );
    }

    #[test]
    fn one_row_has_one_cell_per_capability_in_the_published_order() {
        let published = matrix(&|_| ConnectionState::Ready, &locale());
        let first = &published["platforms"][0];
        let cells = first["capabilities"].as_array().expect("cells");
        assert_eq!(cells.len(), Capability::ALL.len());
        let names: Vec<&str> = cells
            .iter()
            .map(|cell| cell["capability"].as_str().unwrap_or_default())
            .collect();
        assert_eq!(
            names,
            vec![
                "voice",
                "images",
                "files",
                "threads",
                "reactions",
                "typing",
                "streaming"
            ]
        );
    }

    /// AC4 — the published row for an unconnected platform carries no
    /// capability, so the matrix cannot promise what the gateway cannot send.
    #[test]
    fn an_unconnected_platform_publishes_no_capability() {
        let profile = roster::platform("slack").expect("slack");
        let published = row(profile, ConnectionState::MissingCredentials, &locale());
        for entry in &published.capabilities {
            assert_eq!(entry.support, Support::No, "{}", entry.capability);
        }
    }

    #[test]
    fn a_connected_platform_publishes_its_platform_capability() {
        let profile = roster::platform("telegram").expect("telegram");
        let published = row(profile, ConnectionState::Ready, &locale());
        let files = published
            .capabilities
            .iter()
            .find(|entry| entry.capability == "files")
            .expect("files cell");
        assert_eq!(files.support, Support::Yes);
    }

    /// AC5 — the published matrix tells an operator where a credential goes
    /// and never carries a value.
    #[test]
    fn the_published_matrix_names_the_vault_path_and_no_value() {
        let credentials = credentials();
        assert_eq!(credentials["vault_path"], "secret/gbo/{org}/{branch}/{bot}");
        assert_eq!(credentials["key"], "the credential_fields entry, verbatim");
    }

    #[test]
    fn the_summary_states_the_breadth_of_the_roster() {
        let summary = summary();
        let documented = summary["platforms_documented"].as_u64().unwrap_or_default();
        let deliverable = summary["platforms_deliverable"]
            .as_u64()
            .unwrap_or_default();
        let pending = summary["platforms_pending"].as_u64().unwrap_or_default();
        let end_to_end = summary["platforms_end_to_end"].as_u64().unwrap_or_default();
        let total = summary["platforms_total"].as_u64().unwrap_or_default();
        assert_eq!(documented, deliverable, "documented == deliverable");
        assert_eq!(documented, roster::PLATFORMS.len() as u64);
        assert_eq!(pending, roster::PENDING_PLATFORMS.len() as u64);
        assert_eq!(total, documented + pending);
        // The four channel-crate families are compiled by `all-apps`, the
        // socket carries web, and one gateway-http row (`mattermost`) answers
        // inbound turns through `inbound::webhook`. Every other published row
        // is a send contract without an inbound route, so it must not be
        // counted as end to end.
        assert_eq!(end_to_end, 6);
        assert!(end_to_end < documented, "the honest count is smaller");
        assert_eq!(
            summary["adapters_built_in"].as_u64().unwrap_or_default()
                + summary["adapters_feature_gated"]
                    .as_u64()
                    .unwrap_or_default()
                + summary["adapters_generic"].as_u64().unwrap_or_default(),
            deliverable
        );
    }

    /// A pending platform is published with its true status instead of being
    /// hidden: `voice` has no telephony transport, so its row says `none`.
    #[test]
    fn a_pending_platform_is_published_without_a_delivery_path() {
        let published = matrix(&|_| ConnectionState::Ready, &locale());
        let pending = published["pending"].as_array().expect("pending rows");
        assert_eq!(pending.len(), roster::PENDING_PLATFORMS.len());
        let voice = pending
            .iter()
            .find(|row| row["platform"] == "voice")
            .expect("voice is a published pending row");
        assert_eq!(voice["delivery"], "none");
    }

    /// Every published row names how it is delivered, and the end-to-end flag
    /// agrees with that path. A row whose adapter is not compiled in this build
    /// publishes `unavailable` instead of promising a transport.
    #[test]
    fn every_published_row_names_its_delivery_path() {
        let published = matrix(&|_| ConnectionState::Ready, &locale());
        for row in published["platforms"].as_array().expect("rows") {
            let delivery = row["delivery"].as_str().unwrap_or_default();
            let connection = row["connection"].as_str().unwrap_or_default();
            if connection == "adapter_unavailable" {
                assert_eq!(delivery, "unavailable", "{}", row["platform"]);
                continue;
            }
            assert_ne!(delivery, "none", "published row without a path");
            assert_ne!(delivery, "unavailable", "published row without a path");
            let platform = row["platform"].as_str().unwrap_or_default();
            let answers_inbound = roster::platform(platform).is_some_and(|p| p.answers_inbound);
            let end_to_end = row["end_to_end"].as_bool().unwrap_or(false);
            assert_eq!(
                end_to_end,
                delivery == "socket"
                    || delivery.starts_with("channel-crate:")
                    || (delivery == "gateway-http" && answers_inbound),
                "{delivery} disagrees with end_to_end"
            );
        }
    }

    /// #3094 — the row whose inbound route answers a turn publishes
    /// `end_to_end: true`; every other generic row keeps `false` because it has
    /// a send contract and no inbound-to-answer wiring.
    #[test]
    fn the_answered_gateway_row_is_end_to_end_and_the_others_are_not() {
        let published = matrix(&|_| ConnectionState::Ready, &locale());
        let mut answered: Vec<String> = Vec::new();
        for row in published["platforms"].as_array().expect("rows") {
            let delivery = row["delivery"].as_str().unwrap_or_default();
            let end_to_end = row["end_to_end"].as_bool().unwrap_or(false);
            if delivery == "gateway-http" && end_to_end {
                answered.push(row["platform"].as_str().unwrap_or_default().to_string());
            }
        }
        assert_eq!(answered, vec!["mattermost".to_string()]);
    }

    #[test]
    fn a_row_names_its_credential_fields_and_never_a_value() {
        let profile = roster::platform("telegram").expect("telegram");
        let published = row(profile, ConnectionState::Ready, &locale());
        assert_eq!(
            published.credential_fields,
            vec!["telegram-bot-token", "telegram-webhook-secret"]
        );
    }

    /// A channel id a webhook sends in a different shape still resolves, so a
    /// connected channel never silently becomes "unknown".
    #[test]
    fn a_row_is_addressable_by_a_channel_id_in_any_shape() {
        let ready = &|profile: &'static PlatformProfile| {
            let _ = profile;
            ConnectionState::Ready
        };
        let published = platform_row(" WhatsApp ", ready, &locale()).expect("whatsapp row");
        assert_eq!(published["platform"], "whatsapp");
        let name = published["name"].as_str().unwrap_or_default();
        assert!(!name.is_empty(), "the published row carries a name");
        assert!(
            !name.starts_with('['),
            "the name is a catalogue label: {name}"
        );
    }

    #[test]
    fn an_unknown_platform_has_no_published_row() {
        let ready = &|_: &'static PlatformProfile| ConnectionState::Ready;
        assert!(platform_row("carrier-pigeon", ready, &locale()).is_none());
    }
}
