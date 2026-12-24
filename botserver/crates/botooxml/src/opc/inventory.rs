//! OPC package inventory: member metadata, content types, main part and profile.

use crate::error::CoreError;
use crate::format::DocumentFormat;
use crate::limits::Limits;
use crate::opc::content_types::ContentTypes;
use crate::opc::relationships::{
    Relationships, TargetMode, OFFICE_DOCUMENT_STRICT, OFFICE_DOCUMENT_TRANSITIONAL,
};
use crate::opc::normalize_part_name;
use crate::sha256::sha256;
use crate::xml::XmlSourceMap;
use crate::zip::{Compression, ZipArchive, ZipMember};

/// Normalized path of the OPC content-types part.
pub const CONTENT_TYPES_PART: &str = "[content_types].xml";
/// Normalized path of the package root relationships part.
pub const ROOT_RELS_PART: &str = "_rels/.rels";

/// Semantic role of an inventoried member.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemberRole {
    ContentTypes,
    Relationships,
    MainPart,
    Xml,
    Media,
    EmbeddedObject,
    Macro,
    Other,
}

impl MemberRole {
    /// Stable label used in inventory reports.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ContentTypes => "content_types",
            Self::Relationships => "relationships",
            Self::MainPart => "main_part",
            Self::Xml => "xml",
            Self::Media => "media",
            Self::EmbeddedObject => "embedded_object",
            Self::Macro => "macro",
            Self::Other => "other",
        }
    }
}

/// Package profile flags. Any active, signed or unsupported profile prohibits
/// preservation writes in the initial core profile.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PackageProfile {
    pub macro_enabled: bool,
    pub signed: bool,
    pub encrypted: bool,
    pub active_content: bool,
    pub unsupported: Option<String>,
}

impl PackageProfile {
    /// True only for the standard profile.
    #[must_use]
    pub fn preservation_allowed(&self) -> bool {
        !self.macro_enabled
            && !self.signed
            && !self.encrypted
            && !self.active_content
            && self.unsupported.is_none()
    }

    /// Primary label for the profile.
    #[must_use]
    pub fn label(&self) -> &'static str {
        if self.encrypted {
            "encrypted"
        } else if self.signed {
            "signed"
        } else if self.macro_enabled {
            "macro_enabled"
        } else if self.active_content {
            "active_content"
        } else if self.unsupported.is_some() {
            "unsupported"
        } else {
            "standard"
        }
    }
}

/// One inventoried ZIP member with bounded metadata and exact raw identity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpcMember {
    pub index: usize,
    pub name: String,
    pub normalized_name: String,
    pub order: usize,
    pub compression: Compression,
    pub compression_method: u16,
    pub crc32: u32,
    pub compressed_size: u64,
    pub uncompressed_size: u64,
    pub raw_copy_capable: bool,
    /// SHA-256 of the exact compressed member bytes.
    pub raw_sha256: [u8; 32],
    pub role: MemberRole,
    pub content_type: Option<String>,
}

/// Fully inventoried OPC package that owns its bytes.
#[derive(Debug, Clone)]
pub struct OpcPackage {
    zip: ZipArchive,
    pub members: Vec<OpcMember>,
    pub content_types: ContentTypes,
    /// Normalized main-part name (for example `word/document.xml`).
    pub main_part: String,
    /// Original spelling of the main part.
    pub main_part_name: String,
    pub document_format: DocumentFormat,
    pub profile: PackageProfile,
    pub root_relationships: Relationships,
    /// All parsed `.rels` parts, root first then container order.
    pub relationships: Vec<Relationships>,
    /// SHA-256 of the exact package bytes.
    pub package_sha256: [u8; 32],
}

impl OpcPackage {
    /// Validates an OPC package and records its complete inventory.
    pub fn parse(bytes: Vec<u8>, limits: &Limits) -> Result<Self, CoreError> {
        let package_sha256 = sha256(&bytes);
        let zip = ZipArchive::parse(bytes, limits)?;

        let content_types_member = zip
            .find_normalized(CONTENT_TYPES_PART)
            .ok_or(CoreError::InvalidZip("missing [Content_Types].xml"))?;
        if content_types_member.is_directory {
            return Err(CoreError::InvalidZip(
                "[Content_Types].xml cannot be a directory",
            ));
        }
        let content_types_bytes = zip
            .read_normalized(CONTENT_TYPES_PART, limits)?
            .ok_or(CoreError::InvalidZip("missing [Content_Types].xml"))?;
        let content_types_map = XmlSourceMap::parse(&content_types_bytes, limits)?;
        let content_types = ContentTypes::parse(&content_types_map)?;

        let root_rels_bytes = zip
            .read_normalized(ROOT_RELS_PART, limits)?
            .ok_or(CoreError::InvalidRelationship(
                "missing package relationships part",
            ))?;
        let root_rels_map = XmlSourceMap::parse(&root_rels_bytes, limits)?;
        let root_relationships = Relationships::parse_root(&root_rels_map)?;
        root_relationships.validate_targets_exist(|target| {
            zip.find_normalized(target)
                .is_some_and(|member| !member.is_directory)
        })?;

        let mut main_edges = root_relationships.edges().iter().filter(|edge| {
            edge.rel_type == OFFICE_DOCUMENT_TRANSITIONAL
                || edge.rel_type == OFFICE_DOCUMENT_STRICT
        });
        let main_edge = main_edges
            .next()
            .ok_or(CoreError::InvalidRelationship(
                "missing officeDocument main relationship",
            ))?;
        if main_edges.next().is_some() {
            return Err(CoreError::InvalidRelationship(
                "ambiguous officeDocument main relationship",
            ));
        }
        if main_edge.target_mode != TargetMode::Internal {
            return Err(CoreError::InvalidRelationship(
                "main document relationship must be internal",
            ));
        }
        let main_part = main_edge
            .resolved_part
            .clone()
            .ok_or(CoreError::InvalidRelationship("missing main part target"))?;
        let main_member = zip
            .find_normalized(&main_part)
            .filter(|member| !member.is_directory)
            .ok_or(CoreError::InvalidRelationship("missing main part"))?;
        let main_part_name = main_member.name.clone();
        let main_content_type = content_types.resolve(&main_part).ok_or(
            CoreError::InvalidRelationship("main part has no content type"),
        )?;
        let document_format = classify_main_content_type(main_content_type).ok_or(
            CoreError::UnsupportedFormat("unsupported main-part content type"),
        )?;

        let mut relationships: Vec<Relationships> = vec![root_relationships.clone()];
        for member in zip.members() {
            if member.is_directory
                || member.normalized_name == ROOT_RELS_PART
                || !member.normalized_name.ends_with(".rels")
            {
                continue;
            }
            let rels_bytes = zip.read_member(member.index, limits)?;
            let rels_map = XmlSourceMap::parse(&rels_bytes, limits)?;
            let parsed = Relationships::parse_rels_part(&member.name, &rels_map)?;
            parsed.validate_targets_exist(|target| {
                zip.find_normalized(target)
                    .is_some_and(|entry| !entry.is_directory)
            })?;
            relationships.push(parsed);
        }

        let mut profile = PackageProfile::default();
        let mut members: Vec<OpcMember> = Vec::with_capacity(zip.members().len());
        for member in zip.members() {
            let content_type = if member.is_directory {
                None
            } else {
                content_types.resolve(&member.normalized_name).map(str::to_string)
            };
            let role = classify_role(member, &main_part, content_type.as_deref());
            if role == MemberRole::Macro {
                profile.macro_enabled = true;
                profile.active_content = true;
            }
            if role == MemberRole::EmbeddedObject {
                profile.active_content = true;
            }
            if member.normalized_name.starts_with("_xmlsignatures/") {
                profile.signed = true;
            }
            if let Some(content_type) = &content_type {
                let lower = content_type.to_ascii_lowercase();
                if lower.contains("macroenabled")
                    || lower.contains("vbaproject")
                    || lower.contains("vba")
                {
                    profile.macro_enabled = true;
                    profile.active_content = true;
                }
                if lower.contains("digital-signature") || lower.contains("xmlsignature") {
                    profile.signed = true;
                }
            }
            members.push(OpcMember {
                index: member.index,
                name: member.name.clone(),
                normalized_name: member.normalized_name.clone(),
                order: member.index,
                compression: member.compression,
                compression_method: member.compression_method,
                crc32: member.crc32,
                compressed_size: member.compressed_size,
                uncompressed_size: member.uncompressed_size,
                raw_copy_capable: member.raw_copy_capable,
                raw_sha256: member.raw_sha256,
                role,
                content_type,
            });
        }

        Ok(Self {
            zip,
            members,
            content_types,
            main_part,
            main_part_name,
            document_format,
            profile,
            root_relationships,
            relationships,
            package_sha256,
        })
    }

    /// Exact package bytes.
    #[must_use]
    pub fn bytes(&self) -> &[u8] {
        self.zip.bytes()
    }

    /// True when preservation writes are allowed for this profile.
    #[must_use]
    pub fn preservation_allowed(&self) -> bool {
        self.profile.preservation_allowed()
    }

    /// Refuses preservation writes for signed, macro-enabled or active packages.
    pub fn require_preservation_allowed(&self) -> Result<(), CoreError> {
        if self.preservation_allowed() {
            Ok(())
        } else {
            Err(CoreError::UnsupportedFormat(
                "signed, macro-enabled or active package profile",
            ))
        }
    }

    /// Finds an inventoried member by normalized name.
    #[must_use]
    pub fn member(&self, normalized: &str) -> Option<&OpcMember> {
        self.members
            .iter()
            .find(|member| member.normalized_name == normalized)
    }

    /// Reads a part's decompressed bytes with limits and CRC verification.
    pub fn read_part(&self, name: &str, limits: &Limits) -> Result<Option<Vec<u8>>, CoreError> {
        let normalized = normalize_part_name(name)?;
        self.read_normalized_part(&normalized, limits)
    }

    /// Reads a normalized part's decompressed bytes.
    pub fn read_normalized_part(
        &self,
        normalized: &str,
        limits: &Limits,
    ) -> Result<Option<Vec<u8>>, CoreError> {
        if let Some(member) = self.zip.find_normalized(normalized) {
            if member.is_directory {
                return Err(CoreError::InvalidTarget(
                    "directory entry is not a package part",
                ));
            }
        }
        self.zip.read_normalized(normalized, limits)
    }

    /// Reads and parses a part as a lossless XML source map.
    pub fn read_xml_part(
        &self,
        name: &str,
        limits: &Limits,
    ) -> Result<Option<XmlSourceMap>, CoreError> {
        match self.read_part(name, limits)? {
            Some(bytes) => XmlSourceMap::parse(&bytes, limits).map(Some),
            None => Ok(None),
        }
    }
}

fn classify_main_content_type(content_type: &str) -> Option<DocumentFormat> {
    let lower = content_type.to_ascii_lowercase();
    if lower.contains("wordprocessingml.document.main+xml")
        || lower.contains("wordprocessingml.template.main+xml")
        || lower.contains("wordprocessingml.document.macroenabled.main+xml")
        || lower.contains("wordprocessingml.template.macroenabled.main+xml")
        || lower.contains("ms-word.document.macroenabled.main+xml")
        || lower.contains("ms-word.template.macroenabledtemplate.main+xml")
    {
        return Some(DocumentFormat::Docx);
    }
    if lower.contains("spreadsheetml.sheet.main+xml")
        || lower.contains("spreadsheetml.template.main+xml")
        || lower.contains("ms-excel.sheet.macroenabled.main+xml")
        || lower.contains("ms-excel.template.macroenabled.main+xml")
    {
        return Some(DocumentFormat::Xlsx);
    }
    if lower.contains("presentationml.presentation.main+xml")
        || lower.contains("presentationml.slideshow.main+xml")
        || lower.contains("presentationml.template.main+xml")
        || lower.contains("ms-powerpoint.presentation.macroenabled.main+xml")
        || lower.contains("ms-powerpoint.slideshow.macroenabled.main+xml")
        || lower.contains("ms-powerpoint.template.macroenabled.main+xml")
    {
        return Some(DocumentFormat::Pptx);
    }
    None
}

fn classify_role(
    member: &ZipMember,
    main_part: &str,
    content_type: Option<&str>,
) -> MemberRole {
    let name = member.normalized_name.as_str();
    if name == CONTENT_TYPES_PART {
        return MemberRole::ContentTypes;
    }
    if name.ends_with(".rels") {
        return MemberRole::Relationships;
    }
    if name == main_part {
        return MemberRole::MainPart;
    }
    if name.contains("vbaproject")
        || name.contains("vbadata")
        || name.contains("/macrosheets/")
        || name == "vbaproject.bin"
    {
        return MemberRole::Macro;
    }
    if name.contains("/embeddings/")
        || name.starts_with("embeddings/")
        || name.contains("activex/")
        || name.contains("/activex/")
    {
        return MemberRole::EmbeddedObject;
    }
    let content_type_lower = content_type.map(str::to_ascii_lowercase);
    if let Some(content_type_lower) = &content_type_lower {
        if content_type_lower.starts_with("image/")
            || content_type_lower.starts_with("audio/")
            || content_type_lower.starts_with("video/")
        {
            return MemberRole::Media;
        }
        if content_type_lower.contains("oleobject")
            || content_type_lower.contains("activex")
            || content_type_lower.contains("vbaproject")
        {
            return MemberRole::EmbeddedObject;
        }
        if content_type_lower.contains("digital-signature")
            || content_type_lower.contains("xmlsignature")
        {
            return MemberRole::Other;
        }
        if content_type_lower.ends_with("+xml")
            || content_type_lower == "application/xml"
            || content_type_lower == "text/xml"
        {
            return MemberRole::Xml;
        }
    }
    if name.starts_with("word/media/")
        || name.starts_with("ppt/media/")
        || name.starts_with("xl/media/")
    {
        return MemberRole::Media;
    }
    if name.ends_with(".xml") || name.ends_with(".rels") {
        return MemberRole::Xml;
    }
    MemberRole::Other
}
