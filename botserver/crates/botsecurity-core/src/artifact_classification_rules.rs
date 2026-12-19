//! Artifact classes and the policy decision table (#3718).

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use super::{codes, Classification, ClassificationLevel};

impl Classification {
    fn metadata(&self, artifact: ArtifactKind, downgraded: bool) -> ArtifactMetadata {
        ArtifactMetadata {
            artifact: artifact.as_str(),
            classification: self.level,
            label: self.visible_label().to_string(),
            watermark: self.required_watermark().map(str::to_string),
            source_revision: self.source_revision.clone(),
            audience: self.audience.clone(),
            expires_at: self.expires_at,
            storage_owner: self.storage_owner.clone(),
            cleanup_rule: self.cleanup_rule.clone(),
            durable: artifact.is_durable(),
            downgraded,
        }
    }
}

/// One derived artifact class in the #3718 inventory.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArtifactKind {
    Thumbnail,
    Preview,
    Pdf,
    PresentationPreview,
    SearchExcerpt,
    Attachment,
    Version,
    Export,
    TemporaryExport,
    Reshare,
    Print,
}

impl ArtifactKind {
    /// Wire token used in metadata and logs (never a file name).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Thumbnail => "thumbnail",
            Self::Preview => "preview",
            Self::Pdf => "pdf",
            Self::PresentationPreview => "presentation_preview",
            Self::SearchExcerpt => "search_excerpt",
            Self::Attachment => "attachment",
            Self::Version => "version",
            Self::Export => "export",
            Self::TemporaryExport => "temporary_export",
            Self::Reshare => "reshare",
            Self::Print => "print",
        }
    }

    /// Hosted and revocable: the server can stop serving it.
    #[must_use]
    pub const fn is_hosted(self) -> bool {
        matches!(
            self,
            Self::Thumbnail | Self::Preview | Self::Pdf | Self::PresentationPreview
        )
    }

    /// A durable authorized copy that revocation cannot recall.
    #[must_use]
    pub const fn is_durable(self) -> bool {
        matches!(self, Self::Attachment | Self::Version | Self::Export)
    }

    /// Renderers that must show a classification label.
    #[must_use]
    pub const fn needs_visible_label(self) -> bool {
        matches!(
            self,
            Self::Thumbnail
                | Self::Preview
                | Self::Pdf
                | Self::PresentationPreview
                | Self::Attachment
                | Self::Version
                | Self::Export
        )
    }

    /// Artifacts that carry the policy watermark when one is required.
    #[must_use]
    pub const fn needs_watermark(self) -> bool {
        matches!(self, Self::Pdf | Self::Export | Self::TemporaryExport)
    }
}

/// Permissions of the caller requesting the artifact. These are independent:
/// print does not grant export, and a hosted preview does not grant reshare.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ArtifactGrant {
    pub view: bool,
    pub edit: bool,
    pub download: bool,
    pub print: bool,
    pub export: bool,
    pub reshare: bool,
}

impl ArtifactGrant {
    /// A reader allowed to view a hosted artifact only.
    #[must_use]
    pub const fn viewer() -> Self {
        Self {
            view: true,
            edit: false,
            download: false,
            print: false,
            export: false,
            reshare: false,
        }
    }

    /// The owner/editor surface: view plus the hosted preview.
    #[must_use]
    pub const fn editor() -> Self {
        Self {
            view: true,
            edit: true,
            download: false,
            print: false,
            export: false,
            reshare: false,
        }
    }

    pub const fn empty() -> Self {
        Self {
            view: false,
            edit: false,
            download: false,
            print: false,
            export: false,
            reshare: false,
        }
    }

    #[must_use]
    pub const fn with_download(mut self) -> Self {
        self.download = true;
        self
    }

    #[must_use]
    pub const fn with_print(mut self) -> Self {
        self.print = true;
        self
    }

    #[must_use]
    pub const fn with_export(mut self) -> Self {
        self.export = true;
        self
    }

    #[must_use]
    pub const fn with_reshare(mut self) -> Self {
        self.reshare = true;
        self
    }
}

/// Metadata attached to a produced artifact. Never contains document bytes,
/// recipients, tokens or a raw storage path.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactMetadata {
    pub artifact: &'static str,
    pub classification: ClassificationLevel,
    pub label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub watermark: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_revision: Option<String>,
    pub audience: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<DateTime<Utc>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub storage_owner: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cleanup_rule: Option<String>,
    pub durable: bool,
    pub downgraded: bool,
}

/// Why an artifact was refused. The explanation is safe to show a user.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactDenial {
    pub code: &'static str,
    pub explanation: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alternative: Option<String>,
}

impl ArtifactDenial {
    fn new(code: &'static str, explanation: impl Into<String>) -> Self {
        Self {
            code,
            explanation: explanation.into(),
            alternative: None,
        }
    }

    #[allow(dead_code)]
    fn with_alternative(mut self, alternative: impl Into<String>) -> Self {
        self.alternative = Some(alternative.into());
        self
    }
}

/// Result of applying the source policy to one artifact class.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum ArtifactDecision {
    Allow(ArtifactMetadata),
    /// The artifact is produced, but a control could not be represented (for
    /// example a thumbnail has no room for the full watermark). The client must
    /// show the downgrade and the label.
    Downgrade(ArtifactMetadata),
    Deny(ArtifactDenial),
}

impl ArtifactDecision {
    #[must_use]
    pub const fn is_allowed(&self) -> bool {
        matches!(self, Self::Allow(_) | Self::Downgrade(_))
    }

    /// Attaches an operator-facing alternative to a denial. Allows and
    /// downgrades are returned unchanged.
    #[must_use]
    pub fn with_alternative(mut self, alternative: impl Into<String>) -> Self {
        if let Self::Deny(denial) = &mut self {
            denial.alternative = Some(alternative.into());
        }
        self
    }

    #[must_use]
    pub fn metadata(&self) -> Option<&ArtifactMetadata> {
        match self {
            Self::Allow(metadata) | Self::Downgrade(metadata) => Some(metadata),
            Self::Deny(_) => None,
        }
    }

    #[must_use]
    pub fn denial(&self) -> Option<&ArtifactDenial> {
        match self {
            Self::Deny(denial) => Some(denial),
            _ => None,
        }
    }
}

/// Apply the source classification to one artifact class.
///
/// `now` is injected so hosted-preview expiry is deterministic in tests.
#[must_use]
pub fn evaluate(
    kind: ArtifactKind,
    classification: &Classification,
    grant: &ArtifactGrant,
    now: DateTime<Utc>,
) -> ArtifactDecision {
    if !grant.view {
        return deny(
            codes::VIEW_DENIED,
            "You do not have permission to view this document.",
        );
    }

    if kind.is_hosted()
        && classification
            .expires_at
            .is_some_and(|expires_at| expires_at <= now)
    {
        return deny(
            codes::PREVIEW_EXPIRED,
            "This hosted preview has expired. Reopen the source document to generate a fresh preview.",
        );
    }

    if kind == ArtifactKind::TemporaryExport && classification.expires_at.is_none() {
        return deny(
            codes::EXPIRY_MISSING,
            "A temporary export needs an expiry policy before it can be produced.",
        );
    }

    if kind.needs_visible_label()
        && classification.level.requires_authored_label()
        && classification
            .label
            .as_deref()
            .map(str::trim)
            .is_none_or(str::is_empty)
    {
        return deny(
            codes::LABEL_REQUIRED,
            "The source classification label is missing; the artifact was not produced.",
        )
        .with_alternative("Ask the document owner to set the classification label, then retry.");
    }

    if kind == ArtifactKind::SearchExcerpt && !classification.level.allows_search_excerpt() {
        return deny(
            codes::SEARCH_EXCERPT_DENIED,
            "A search excerpt would strip the required label and watermark.",
        )
        .with_alternative("Open the labeled preview instead of indexing an excerpt.");
    }

    if kind == ArtifactKind::Reshare {
        if !grant.reshare || !classification.shareable {
            return deny(
                codes::RESHARE_DENIED,
                "The source policy does not allow resharing this derivative.",
            );
        }
        if classification.audience.is_empty() {
            return deny(
                codes::RESHARE_DENIED,
                "The source policy records no approved audience for this derivative.",
            );
        }
    }

    if kind == ArtifactKind::Print && !grant.print {
        return deny(
            codes::PRINT_DENIED,
            "Printing is a separate permission from viewing or exporting.",
        );
    }

    if kind == ArtifactKind::Attachment || kind == ArtifactKind::Version {
        if !grant.download {
            return deny(
                codes::DOWNLOAD_DENIED,
                "A durable copy requires explicit download permission.",
            );
        }
    }

    if kind == ArtifactKind::Export || kind == ArtifactKind::TemporaryExport {
        if !grant.export {
            return deny(
                codes::EXPORT_DENIED,
                "Export is a separate permission from viewing, printing or resharing.",
            );
        }
        if !classification.export_authorized {
            return deny(
                codes::EXPORT_POLICY_DENIED,
                "The source classification policy does not authorize export.",
            )
            .with_alternative("Ask the document owner for an export-approved copy.");
        }
    }

    // A thumbnail renders at a few hundred pixels; it carries the label but not
    // the full watermark. Mark that honestly rather than claiming the artifact
    // is fully watermarked.
    if kind == ArtifactKind::Thumbnail
        && classification.level.is_marked()
        && classification.required_watermark().is_some()
    {
        return ArtifactDecision::Downgrade(classification.metadata(kind, true));
    }

    ArtifactDecision::Allow(classification.metadata(kind, false))
}

fn deny(code: &'static str, explanation: &str) -> ArtifactDecision {
    ArtifactDecision::Deny(ArtifactDenial::new(code, explanation))
}
