//! #3699 — explicit native MPP support matrix.
//!
//! The decoder is intentionally not implied by a file extension. Until a
//! licensed, versioned binary reader is shipped, every native MPP generation
//! stays `unsupported` and the caller must offer Project XML. Keeping the
//! matrix beside the importer prevents a future UI from advertising a version
//! merely because a parser dependency was added to one build.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct MppVersionSupport {
    pub id: &'static str,
    pub product: &'static str,
    pub status: &'static str,
    pub note: &'static str,
}

pub(super) const MPP_SUPPORT_MATRIX: &[MppVersionSupport] = &[
    MppVersionSupport { id: "MPP12", product: "Project 2007", status: "unsupported", note: "Save as Project XML" },
    MppVersionSupport { id: "MPP14", product: "Project 2010", status: "unsupported", note: "Save as Project XML" },
    MppVersionSupport { id: "MPP15", product: "Project 2013", status: "unsupported", note: "Save as Project XML" },
    MppVersionSupport { id: "MPP16", product: "Project 2016", status: "unsupported", note: "Save as Project XML" },
    MppVersionSupport { id: "MPP17", product: "Project 2019", status: "unsupported", note: "Save as Project XML" },
    MppVersionSupport { id: "MPP18", product: "Project 2021", status: "unsupported", note: "Save as Project XML" },
    MppVersionSupport { id: "MPP19", product: "Project 2024", status: "unsupported", note: "Save as Project XML" },
];

#[cfg(test)]
mod tests {
    use super::MPP_SUPPORT_MATRIX;

    #[test]
    fn every_known_generation_is_explicitly_refused_until_a_reader_exists() {
        assert_eq!(MPP_SUPPORT_MATRIX.len(), 7);
        assert!(MPP_SUPPORT_MATRIX.iter().all(|entry| entry.status == "unsupported"));
        assert!(MPP_SUPPORT_MATRIX.iter().all(|entry| entry.note == "Save as Project XML"));
    }
}
