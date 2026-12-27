//! Lossless XML parsing and namespace resolution.

pub mod namespaces;
pub mod source_map;

pub(crate) use source_map::is_xml_char;
pub use source_map::{
    MiscKind, TextKind, XmlAttribute, XmlElement, XmlMisc, XmlSourceMap, XmlText,
};
