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

    PlatformMatrixRow {
        platform: profile.id.to_string(),
        name,
        transport: profile.transport,
        adapter: profile.adapter,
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

    json!({
        "platforms": rows,
        "summary": summary(),
        "columns": columns(),
        "credentials": credentials(),
    })
}

/// Where an operator writes a channel credential, published with the matrix so
/// the published document says how to connect a channel, not only what it can
/// do. No value is ever published — only the shape.
pub fn credentials() -> Value {
    json!({
        "vault_path": super::credentials::VAULT_PATH_PATTERN,
        "field_pattern": "{platform}-{field}",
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
pub fn summary() -> Value {
    let total = roster::PLATFORMS.len();
    let deliverable = roster::deliverable_platforms().count();
    let pending = roster::pending_platforms().count();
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
        "platforms_documented": total,
        "platforms_deliverable": deliverable,
        "platforms_pending": pending,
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
            platforms.len() >= 20,
            "the gateway documents at least 20 platforms, found {}",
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
        assert_eq!(
            credentials["vault_path"],
            "secret/gbo/{org}/{branch}/{bot}/{platform}"
        );
        assert_eq!(credentials["field_pattern"], "{platform}-{field}");
    }

    #[test]
    fn the_summary_states_the_breadth_of_the_roster() {
        let summary = summary();
        assert!(summary["platforms_documented"].as_u64().unwrap_or_default() >= 20);
        assert_eq!(
            summary["platforms_deliverable"]
                .as_u64()
                .unwrap_or_default()
                + summary["platforms_pending"].as_u64().unwrap_or_default(),
            summary["platforms_documented"].as_u64().unwrap_or_default()
        );
        assert_eq!(
            summary["adapters_built_in"].as_u64().unwrap_or_default()
                + summary["adapters_feature_gated"]
                    .as_u64()
                    .unwrap_or_default()
                + summary["adapters_generic"].as_u64().unwrap_or_default(),
            summary["platforms_deliverable"]
                .as_u64()
                .unwrap_or_default()
        );
    }

    #[test]
    fn a_row_names_its_credential_fields_and_never_a_value() {
        let profile = roster::platform("telegram").expect("telegram");
        let published = row(profile, ConnectionState::Ready, &locale());
        assert_eq!(
            published.credential_fields,
            vec!["bot-token", "webhook-secret"]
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
