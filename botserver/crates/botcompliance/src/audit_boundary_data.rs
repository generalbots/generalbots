//! Static per-edition audit boundary declarations (#3581).
//!
//! Split from `audit_boundary.rs` so each file stays under the 450-line limit.

use super::{
    responsibility, AuditBoundary, BoundaryStatus, Responsibility, ResponsibilityParty,
};

pub(super) const VERSION_SOURCE: &str =
    "Cargo.toml workspace version and the release MANIFEST.json";

/// Events that require the scope statement to be reviewed again.
pub const REVIEW_TRIGGERS: [&str; 4] = [
    "a release tag that changes the deployed version",
    "a new supplier, data category or processing location",
    "a product-matrix change that moves an app between tiers",
    "a connector or workflow that changes the data flow",
];

pub(super) const CLOUD: AuditBoundary = AuditBoundary {
    edition: "cloud",
    product_profile: ".product",
    matrix_tier: "cloud",
    release_inventory: &[
        "botserver-linux-x86_64",
        "generalbots-linux-x86_64.tar.gz",
        "MANIFEST.json",
        "SHA256SUMS",
    ],
    version_source: VERSION_SOURCE,
    audit_owner: "General Bots platform operations for the hosted workspace",
    reviewer: "the customer's compliance administrator, scoped to its own tenant",
    owner_role: "security lead",
    systems: &[
        "botserver API and its handler crates",
        "botui suite, cloud and login surfaces",
        "Drive object storage",
        "PostgreSQL database",
        "Vault secret store",
        "directory identity service",
        "cache service",
        "vector database",
        "mail service when configured",
        "model gateway when configured",
    ],
    responsibilities: &[
        responsibility(
            "tenant isolation and the hosted control plane",
            ResponsibilityParty::Operator,
            "branch scope and the tenant isolation regression suite",
        ),
        responsibility(
            "audit trail storage, review and export",
            ResponsibilityParty::Operator,
            "hash-chained security decision audit store and the compliance review UI",
        ),
        responsibility(
            "authentication, session issue and revocation",
            ResponsibilityParty::Operator,
            "JWT verifier, session store and logout revocation",
        ),
        responsibility(
            "role assignment and user lifecycle inside the tenant",
            ResponsibilityParty::Customer,
            "RBAC route table and the tenant administration screens",
        ),
        responsibility(
            "data classification and retention choices for tenant content",
            ResponsibilityParty::Customer,
            "tenant policy; the product provides no per-data-type retention default",
        ),
        responsibility(
            "identity federation",
            ResponsibilityParty::Supplier,
            "directory supplier assurance record",
        ),
        responsibility(
            "model inference for hosted assistants",
            ResponsibilityParty::Supplier,
            "model supplier assurance record",
        ),
    ],
    in_scope: &[
        "authentication and session revocation",
        "tenant-scoped administrative changes (roles, groups, settings)",
        "credential and webhook lifecycle (create, rotate, revoke)",
        "privileged data access and connector search",
        "security exceptions with an owner and expiry",
        "release provenance for the deployed build",
    ],
    out_of_scope: &[
        "activity on the customer's own devices outside the hosted workspace",
        "content of documents, mail and messages (only the action is recorded)",
        "the cloud provider's hypervisor and network telemetry (contract dependency)",
    ],
    retention_days: 365,
    review_period_days: 365,
    restricted_evidence_ref: "restricted://assurance/scope/cloud",
    status: BoundaryStatus::InReview,
    claim: "The hosted edition records administrative and security events for each tenant; it does not store the content of the records an action touched.",
};

pub(super) const DESKTOP: AuditBoundary = AuditBoundary {
    edition: "desktop",
    product_profile: ".product.gblite",
    matrix_tier: "gblite",
    release_inventory: &[
        "generalbots.exe",
        "generalbots-<version>-setup.exe",
        "generalbots-<version>.msi",
        "SHA256SUMS-windows.txt",
    ],
    version_source: VERSION_SOURCE,
    audit_owner: "the local operator of the installed application",
    reviewer: "the local operator (single-user installation)",
    owner_role: "desktop release manager",
    systems: &[
        "botserver sidecar and its local API",
        "botui desktop shell",
        "local Drive object storage",
        "local PostgreSQL database",
        "the local model runtime when configured",
    ],
    responsibilities: &[
        responsibility(
            "local database, Drive storage and sidecar lifecycle",
            ResponsibilityParty::Operator,
            "sidecar health checks and the local storage paths",
        ),
        responsibility(
            "local sign-in, password changes and RBAC",
            ResponsibilityParty::Operator,
            "local administrator record and the auth middleware",
        ),
        responsibility(
            "the Windows host, its patches and disk encryption",
            ResponsibilityParty::Customer,
            "deployment policy; the product does not encrypt the disk",
        ),
        responsibility(
            "model inference when a hosted model is configured",
            ResponsibilityParty::Supplier,
            "model supplier assurance record",
        ),
        responsibility(
            "mail delivery when an external mail account is configured",
            ResponsibilityParty::Supplier,
            "mail supplier assurance record",
        ),
    ],
    in_scope: &[
        "local authentication and password changes",
        "local settings and integration changes",
        "document and Drive actions performed on this machine",
        "security exceptions with an owner and expiry",
    ],
    out_of_scope: &[
        "tenant signup, billing and other cloud-only administration",
        "cross-tenant administration (the edition has no tenants)",
        "platform review of the local trail (no platform operator exists in this edition)",
    ],
    retention_days: 180,
    review_period_days: 365,
    restricted_evidence_ref: "restricted://assurance/scope/desktop",
    status: BoundaryStatus::InReview,
    claim: "The desktop edition keeps its audit trail on the machine it runs on; the local operator is the audit owner.",
};

pub(super) const OS: AuditBoundary = AuditBoundary {
    edition: "os",
    product_profile: ".product.desktop-local",
    matrix_tier: "desktop-local",
    release_inventory: &[
        "generalbots-linux-x86_64",
        "generalbots-<version>-linux-x86_64.deb",
        "generalbots-<version>-macos-<arch>.dmg",
        "generalbots-os.iso.zst.*.part",
        "SHA256SUMS-os",
    ],
    version_source: VERSION_SOURCE,
    audit_owner: "the owner of the appliance image",
    reviewer: "the device owner or the operator who provisioned the image",
    owner_role: "appliance owner",
    systems: &[
        "botserver sidecar on the appliance image",
        "botui suite shell",
        "local Drive object storage",
        "local PostgreSQL database",
        "the signed appliance image and update path",
        "the local model runtime when configured",
    ],
    responsibilities: &[
        responsibility(
            "the appliance image, boot chain and update path",
            ResponsibilityParty::Operator,
            "desktop-os-hardening workflow and the signed release manifest",
        ),
        responsibility(
            "local sign-in, session and device configuration",
            ResponsibilityParty::Operator,
            "auth middleware and the local administrator record",
        ),
        responsibility(
            "physical custody, disk encryption and device disposal",
            ResponsibilityParty::Customer,
            "deployment policy; the product does not encrypt the disk",
        ),
        responsibility(
            "bundled third-party services and their upstream fixes",
            ResponsibilityParty::Supplier,
            "3rdparty.toml pins and LICENSES-desktop.md",
        ),
        responsibility(
            "model inference when a hosted model is configured",
            ResponsibilityParty::Supplier,
            "model supplier assurance record",
        ),
    ],
    in_scope: &[
        "local sign-in and session events",
        "configuration changes made through the shell",
        "security exceptions with an owner and expiry",
    ],
    out_of_scope: &[
        "hosted multi-tenant administration",
        "cloud billing and subscription events",
        "central collection of the local trail (the image has no platform operator)",
    ],
    retention_days: 180,
    review_period_days: 365,
    restricted_evidence_ref: "restricted://assurance/scope/os",
    status: BoundaryStatus::InReview,
    claim: "The appliance edition records local security events for the device owner; it does not provide a hosted, centrally reviewed trail.",
};

