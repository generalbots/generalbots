//! Typed commercial context shared by cloud, products, billing and XRM (#4225).

use std::fmt;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Stable installation id seeded by migration `6.9.100` for existing
/// deployments (see `botserver/migrations/6.9.100-saas-providers-and-accounts`).
pub const LOCAL_INSTALLATION_ID: &str = "00000000-0000-0000-0000-0000000000a1";

/// Returns the stable local installation id.
#[must_use]
pub fn local_installation_id() -> Uuid {
    Uuid::from_u128(0xa1)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActorKind {
    PlatformAdmin,
    ProviderStaff,
    CustomerAdmin,
    EndUser,
}

impl ActorKind {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::PlatformAdmin => "platform_admin",
            Self::ProviderStaff => "provider_staff",
            Self::CustomerAdmin => "customer_admin",
            Self::EndUser => "end_user",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderStatus {
    Draft,
    Active,
    Paused,
    Retired,
}

impl ProviderStatus {
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "draft" => Some(Self::Draft),
            "active" => Some(Self::Active),
            "paused" => Some(Self::Paused),
            "retired" => Some(Self::Retired),
            _ => None,
        }
    }

    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::Active => "active",
            Self::Paused => "paused",
            Self::Retired => "retired",
        }
    }

    #[must_use]
    pub fn accepts_new_sales(self) -> bool {
        matches!(self, Self::Active)
    }

    #[must_use]
    pub fn preserves_existing_access(self) -> bool {
        matches!(self, Self::Active | Self::Paused | Self::Retired)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CustomerAccountStatus {
    Active,
    Suspended,
    Closed,
}

impl CustomerAccountStatus {
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "active" => Some(Self::Active),
            "suspended" => Some(Self::Suspended),
            "closed" => Some(Self::Closed),
            _ => None,
        }
    }

    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Suspended => "suspended",
            Self::Closed => "closed",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommercialOperation {
    ReadPublic,
    List,
    Count,
    Search,
    Detail,
    Mutate,
    Bulk,
    Export,
    BackgroundJob,
    Event,
    CreateSale,
    RenewContract,
    ManageOffers,
    ManageDomains,
    ManageSettlement,
    ManageGrants,
    RegisterProvider,
    TransferProvider,
    PauseProvider,
    RetireProvider,
}

impl CommercialOperation {
    #[must_use]
    pub fn required_permission(self) -> Permission {
        match self {
            Self::ReadPublic => Permission::PublicRead,
            Self::List | Self::Count | Self::Search | Self::Detail => Permission::ReadCommercial,
            Self::Mutate
            | Self::Bulk
            | Self::Export
            | Self::BackgroundJob
            | Self::Event
            | Self::CreateSale
            | Self::RenewContract => Permission::WriteCommercial,
            Self::ManageOffers => Permission::ManageProviderOffers,
            Self::ManageDomains
            | Self::ManageSettlement
            | Self::ManageGrants
            | Self::RegisterProvider
            | Self::TransferProvider
            | Self::PauseProvider
            | Self::RetireProvider => Permission::PlatformAdmin,
        }
    }

    /// Operations that create or advertise new sales, which are stopped when
    /// the installation's multi-seller switch is rolled back.
    #[must_use]
    pub fn is_seller_write(self) -> bool {
        matches!(
            self,
            Self::ManageOffers | Self::CreateSale | Self::RegisterProvider
        )
    }

    #[must_use]
    pub fn requires_customer_account(self) -> bool {
        matches!(
            self,
            Self::List
                | Self::Count
                | Self::Search
                | Self::Detail
                | Self::Mutate
                | Self::Bulk
                | Self::Export
                | Self::BackgroundJob
                | Self::Event
                | Self::CreateSale
                | Self::RenewContract
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Permission {
    PublicRead,
    ReadCommercial,
    WriteCommercial,
    ManageProviderOffers,
    PlatformAdmin,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommercialRefusalCode {
    Unauthenticated,
    Forbidden,
    InstallationMismatch,
    SellerMismatch,
    AccountProviderMismatch,
    CrossProviderAccess,
    UnresolvedRelationship,
    AmbiguousOwnership,
    ProviderNotActive,
    ProviderPaused,
    ProviderRetired,
    FeatureDisabled,
    StaleRevision,
    DomainUnverified,
    SettlementUnconfigured,
    OfferNotPublished,
    LegacyOwnerUnapproved,
    InvalidInput,
    Conflict,
    OperatingOrgTransferRequired,
    OrganizationInUse,
    BranchInUse,
    DomainConflict,
    ProviderSlugConflict,
    ProviderOrgConflict,
    UpstreamProviderCannotSell,
    RetiredDispositionRequired,
    InvalidStatusTransition,
}

impl CommercialRefusalCode {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Unauthenticated => "unauthenticated",
            Self::Forbidden => "forbidden",
            Self::InstallationMismatch => "installation_mismatch",
            Self::SellerMismatch => "seller_mismatch",
            Self::AccountProviderMismatch => "account_provider_mismatch",
            Self::CrossProviderAccess => "cross_provider_access",
            Self::UnresolvedRelationship => "unresolved_relationship",
            Self::AmbiguousOwnership => "ambiguous_ownership",
            Self::ProviderNotActive => "provider_not_active",
            Self::ProviderPaused => "provider_paused",
            Self::ProviderRetired => "provider_retired",
            Self::FeatureDisabled => "feature_disabled",
            Self::StaleRevision => "stale_revision",
            Self::DomainUnverified => "domain_unverified",
            Self::SettlementUnconfigured => "settlement_unconfigured",
            Self::OfferNotPublished => "offer_not_published",
            Self::LegacyOwnerUnapproved => "legacy_owner_unapproved",
            Self::InvalidInput => "invalid_input",
            Self::Conflict => "conflict",
            Self::OperatingOrgTransferRequired => "operating_org_transfer_required",
            Self::OrganizationInUse => "organization_in_use",
            Self::BranchInUse => "branch_in_use",
            Self::DomainConflict => "domain_conflict",
            Self::ProviderSlugConflict => "provider_slug_conflict",
            Self::ProviderOrgConflict => "provider_org_conflict",
            Self::UpstreamProviderCannotSell => "upstream_provider_cannot_sell",
            Self::RetiredDispositionRequired => "retired_disposition_required",
            Self::InvalidStatusTransition => "invalid_status_transition",
        }
    }

    #[must_use]
    pub fn http_status(self) -> u16 {
        match self {
            Self::Unauthenticated => 401,
            Self::Forbidden
            | Self::InstallationMismatch
            | Self::SellerMismatch
            | Self::AccountProviderMismatch
            | Self::CrossProviderAccess
            | Self::LegacyOwnerUnapproved => 403,
            Self::OperatingOrgTransferRequired => 409,
            Self::OrganizationInUse
            | Self::BranchInUse
            | Self::DomainConflict
            | Self::ProviderSlugConflict
            | Self::ProviderOrgConflict
            | Self::UpstreamProviderCannotSell
            | Self::RetiredDispositionRequired
            | Self::InvalidStatusTransition => 409,
            Self::UnresolvedRelationship
            | Self::AmbiguousOwnership
            | Self::ProviderNotActive
            | Self::ProviderPaused
            | Self::ProviderRetired
            | Self::FeatureDisabled
            | Self::DomainUnverified
            | Self::SettlementUnconfigured
            | Self::OfferNotPublished => 409,
            Self::StaleRevision | Self::Conflict => 409,
            Self::InvalidInput => 400,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommercialRefusal {
    pub code: CommercialRefusalCode,
    pub message: String,
}

impl CommercialRefusal {
    #[must_use]
    pub fn new(code: CommercialRefusalCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }

    #[must_use]
    pub fn http_status(&self) -> u16 {
        self.code.http_status()
    }
}

impl fmt::Display for CommercialRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code.as_str(), self.message)
    }
}

impl std::error::Error for CommercialRefusal {}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderIdentity {
    pub id: Uuid,
    pub installation_id: Uuid,
    pub operating_org_id: Uuid,
    pub commercial_branch_id: Uuid,
    pub slug: String,
    pub display_name: String,
    pub status: ProviderStatus,
    pub revision: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomerAccountIdentity {
    pub id: Uuid,
    pub installation_id: Uuid,
    pub provider_id: Uuid,
    pub customer_org_id: Uuid,
    pub customer_branch_id: Uuid,
    pub service_scope: String,
    pub relationship_id: Uuid,
    pub status: CustomerAccountStatus,
    pub revision: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommercialActor {
    pub user_id: Option<Uuid>,
    pub installation_id: Uuid,
    pub kind: ActorKind,
    pub provider_id: Option<Uuid>,
    pub grant_active: bool,
    pub customer_org_id: Option<Uuid>,
    pub customer_branch_id: Option<Uuid>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommercialContext {
    pub installation_id: Uuid,
    pub seller: ProviderIdentity,
    pub seller_org_id: Uuid,
    pub seller_branch_id: Uuid,
    pub customer_account: Option<CustomerAccountIdentity>,
    pub customer_org_id: Option<Uuid>,
    pub customer_branch_id: Option<Uuid>,
    pub relationship_id: Option<Uuid>,
    pub actor: CommercialActor,
    pub operation: CommercialOperation,
    pub multi_seller_enabled: bool,
}

impl CommercialContext {
    /// Partitioned cache key: installation, seller, account, actor and
    /// permission all participate, so a pooled cache or a reused connection
    /// cannot serve one account's data to another.
    #[must_use]
    pub fn cache_key(&self, namespace: &str, resource: &str) -> String {
        let account = self
            .customer_account
            .as_ref()
            .map_or_else(|| "none".to_string(), |a| a.id.to_string());
        let actor = self
            .actor
            .user_id
            .map_or_else(|| "none".to_string(), |id| id.to_string());
        format!(
            "gb:commercial:v1:{}:{}:seller={}:account={}:actor={}:role={}:perm={:?}:{}",
            namespace,
            self.installation_id,
            self.seller.id,
            account,
            actor,
            self.actor.kind.as_str(),
            self.operation.required_permission(),
            resource
        )
    }

    /// Refuses any context whose installation, seller and account rows do not
    /// agree. This is the last line of defense before a scoped query runs.
    pub fn validate_integrity(&self) -> Result<(), CommercialRefusal> {
        if self.seller.installation_id != self.installation_id
            || self.actor.installation_id != self.installation_id
        {
            return Err(CommercialRefusal::new(
                CommercialRefusalCode::InstallationMismatch,
                "Commercial context crosses installation boundaries.",
            ));
        }
        if self.seller_org_id != self.seller.operating_org_id
            || self.seller_branch_id != self.seller.commercial_branch_id
        {
            return Err(CommercialRefusal::new(
                CommercialRefusalCode::SellerMismatch,
                "Seller organization/branch does not match the registered provider.",
            ));
        }
        if let Some(account) = &self.customer_account {
            if account.installation_id != self.installation_id
                || account.provider_id != self.seller.id
            {
                return Err(CommercialRefusal::new(
                    CommercialRefusalCode::AccountProviderMismatch,
                    "Customer account does not belong to this installation and seller.",
                ));
            }
            if Some(account.customer_org_id) != self.customer_org_id
                || Some(account.customer_branch_id) != self.customer_branch_id
            {
                return Err(CommercialRefusal::new(
                    CommercialRefusalCode::CrossProviderAccess,
                    "Customer organization/branch does not match the linked account.",
                ));
            }
        }
        Ok(())
    }
}
