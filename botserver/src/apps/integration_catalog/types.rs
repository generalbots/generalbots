use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    Featured,
    Llm,
    Productivity,
    Developer,
    Startups,
    SmallBusiness,
    Finance,
    Banking,
    SocialMessaging,
    Lifestyle,
}

impl Category {
    pub const ALL: [Self; 10] = [
        Self::Featured,
        Self::Llm,
        Self::Productivity,
        Self::Developer,
        Self::Startups,
        Self::SmallBusiness,
        Self::Finance,
        Self::Banking,
        Self::SocialMessaging,
        Self::Lifestyle,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Featured => "featured",
            Self::Llm => "llm",
            Self::Productivity => "productivity",
            Self::Developer => "developer",
            Self::Startups => "startups",
            Self::SmallBusiness => "small_business",
            Self::Finance => "finance",
            Self::Banking => "banking",
            Self::SocialMessaging => "social_messaging",
            Self::Lifestyle => "lifestyle",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Featured => "Featured",
            Self::Llm => "LLM Providers",
            Self::Productivity => "Productivity",
            Self::Developer => "Developer",
            Self::Startups => "Startups",
            Self::SmallBusiness => "Small Business",
            Self::Finance => "Finance",
            Self::Banking => "Banking",
            Self::SocialMessaging => "Social & Messaging",
            Self::Lifestyle => "Lifestyle",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Strategy {
    Integrate,
    Improve,
    NewApp,
    Verify,
}

impl Strategy {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Integrate => "integrate",
            Self::Improve => "improve",
            Self::NewApp => "new_app",
            Self::Verify => "verify",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Built,
    Partial,
    Planned,
    Unsupported,
}

impl Status {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Built => "built",
            Self::Partial => "partial",
            Self::Planned => "planned",
            Self::Unsupported => "unsupported",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Priority {
    Must,
    Nice,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AuthMethod {
    #[serde(rename = "oauth2")]
    OAuth2,
    ApiKey,
    Basic,
    Token,
    Protocol,
    AccessKey,
    Unknown,
    Unsupported,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum InputType {
    Text,
    Password,
    Number,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct AuthField {
    pub key: &'static str,
    pub label: &'static str,
    pub input_type: InputType,
    pub secret: bool,
    pub required: bool,
    pub placeholder: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct AuthProfile {
    pub method: AuthMethod,
    pub fields: &'static [AuthField],
    pub instructions: &'static str,
    /// Numbered credential setup guide rendered as an ordered list in the
    /// Integrations detail panel. Kept separate from `instructions` so the
    /// vendor-specific summary stays readable in the API payload.
    pub setup_steps: &'static [&'static str],
    pub least_privilege: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ParameterType {
    String,
    Integer,
    DateTime,
    Json,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Parameter {
    pub name: &'static str,
    #[serde(rename = "type")]
    pub parameter_type: ParameterType,
    pub required: bool,
    pub description: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Risk {
    Low,
    Medium,
    High,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Surface {
    Chat,
    Ui,
    Api,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct ActionTemplate {
    pub key: &'static str,
    pub verb: &'static str,
    pub label: &'static str,
    pub summary: &'static str,
    pub params: &'static [Parameter],
    pub risk: Risk,
    pub requires_approval: bool,
    pub surfaces: &'static [Surface],
}

#[derive(Debug, Clone, Serialize)]
pub struct ProviderAction {
    pub name: String,
    pub verb: &'static str,
    pub label: &'static str,
    pub summary: &'static str,
    pub params: &'static [Parameter],
    pub risk: Risk,
    pub requires_approval: bool,
    pub surfaces: &'static [Surface],
    pub implemented: bool,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct ProviderSeed {
    pub id: &'static str,
    pub name: &'static str,
    pub category: Category,
    pub strategy: Strategy,
    /// #2048 — the only status a seed may declare: `planned` is a product
    /// decision, never inferred. Every other badge is derived from the adapter
    /// registry, so a seed cannot store a status the registry contradicts.
    pub planned: bool,
    pub priority: Priority,
    pub module: Option<&'static str>,
    pub official_docs: Option<&'static str>,
    pub auth: &'static AuthProfile,
    pub actions: &'static [ActionTemplate],
    pub llm_available: bool,
}

/// Provenance of a provider definition returned by the catalog (#2346).
///
/// Every provider shipped by this build is Rust seed data in
/// `integration_catalog/providers/*.rs`, expanded once at boot. The only
/// honest value the server can emit today is therefore `seeded:hardcoded`.
///
/// `operator` and `community` are reserved wire tokens for the DB-backed
/// provider editor described in #2346. That migration (an
/// `integration_providers` table, idempotent seed script and admin CRUD) is
/// deliberately NOT part of this slice: until it exists the server must not
/// claim a definition came from either of them. The frontend normalizes all
/// three tokens so it can render them unchanged when the editor lands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderSource {
    #[serde(rename = "seeded:hardcoded")]
    SeededHardcoded,
}

impl ProviderSource {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::SeededHardcoded => "seeded:hardcoded",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct BankingProfile {
    pub read_only: bool,
    pub environments: &'static [&'static str],
    pub regions: &'static [&'static str],
    pub currencies: &'static [&'static str],
    pub account_types: &'static [&'static str],
    pub read_actions: &'static [&'static str],
}

#[derive(Debug, Clone, Serialize)]
pub struct ProviderItem {
    pub id: &'static str,
    pub name: &'static str,
    pub category: Category,
    pub strategy: Strategy,
    pub status: Status,
    pub priority: Priority,
    /// Where this definition came from (#2346). Serialized as a stable token
    /// so the detail panel can explain provenance instead of assuming every
    /// entry is first-party.
    pub source: ProviderSource,
    /// #4385 — read-only bank feed metadata for Banking providers; `None` for
    /// every other category so catalog placement never invents capabilities.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub banking: Option<BankingProfile>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub module: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub official_docs: Option<&'static str>,
    /// Direct vendor page that issues the credential (token/key/OAuth app).
    /// `None` for unsupported, unknown, keyless or user-supplied endpoints.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub credentials_url: Option<&'static str>,
    pub auth: AuthProfile,
    pub actions: Vec<ProviderAction>,
    pub action_count: usize,
    pub llm_available: bool,
    /// #2048 — whether the adapter registry has this provider at all. The UI
    /// uses it to explain the badge instead of trusting a stored literal.
    pub adapter_present: bool,
    /// #2048 — how many actions the adapter advertises (0 when absent).
    pub adapter_action_count: usize,
}

#[derive(Debug, Serialize)]
pub struct CategorySummary {
    pub id: &'static str,
    pub label: &'static str,
    pub count: usize,
}

#[derive(Debug, Serialize)]
pub struct CatalogTotals {
    pub providers: usize,
    pub actions: usize,
    pub implemented_actions: usize,
}

#[derive(Debug, Serialize)]
pub struct CatalogResponse {
    pub providers: Vec<ProviderItem>,
    pub categories: Vec<CategorySummary>,
    pub totals: CatalogTotals,
    pub provider_count: usize,
    pub action_count: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct LlmAction {
    pub name: String,
    pub summary: &'static str,
    pub params: &'static [Parameter],
    pub risk: Risk,
    pub requires_approval: bool,
    pub implemented: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct LlmProviderSummary {
    pub id: &'static str,
    pub name: &'static str,
    pub category: Category,
    pub status: Status,
    pub action_count: usize,
    pub llm_available: bool,
}
