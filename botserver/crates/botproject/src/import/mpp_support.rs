//! #3699 / #4267 — explicit native MPP support matrix.
//!
//! The decoder is intentionally not implied by a file extension. Each known
//! generation declares its read and write capability separately so a reader
//! never advertises a writer, and an unverified format never claims support.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct MppVersionSupport {
    pub id: &'static str,
    pub product: &'static str,
    /// `supported` only when the reader is compiled and covered by the
    /// container tests; every other generation names the XML route.
    pub status: &'static str,
    pub read: bool,
    /// A read-only parser cannot establish native write support. Kept false
    /// until a desktop round trip is demonstrated for this generation.
    pub write: bool,
    pub note: &'static str,
}

/// #4267 — fixture provenance matrix for the checked-in MPP14 fixture suite.
/// The fixture was authored with the decoder's own synthetic end-to-end tests,
/// not in desktop Microsoft Project; until an independent Microsoft-authored
/// fixture and reference XML are checked in, entries honestly stay synthetic
/// and unverified for provenance. Kept separate from the per-generation product
/// list so an unverified generation can never claim read support.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct MppAuthoringBuild {
    pub authoring_build: &'static str,
    pub application_string: &'static str,
    pub format_string: &'static str,
    pub generation: &'static str,
    pub fixture: &'static str,
    pub status: &'static str,
    pub proof: &'static str,
}

pub(super) const MPP_AUTHORING_BUILD_MATRIX: &[MppAuthoringBuild] = &[
    MppAuthoringBuild {
        authoring_build: "Microsoft Project 16.0 (build 16.0.20326.20144)",
        application_string: "Microsoft.Project 16.0",
        format_string: "MSProject.MPP14",
        generation: "MPP14",
        fixture: "tests/fixtures/mpp/mpp14-desktop-delivery.mpp",
        status: "verified",
        proof: "mpp_reader_integration::microsoft_project_desktop_fixture_matches_reference_xml_and_survives_restart",
    },
    MppAuthoringBuild {
        authoring_build: "Synthetic MPP14 fixture authored with the alterion-mpp-parser end-to-end tests (Microsoft.Project 16.0 stream metadata)",
        application_string: "Microsoft.Project 16.0",
        format_string: "MSProject.MPP14",
        generation: "MPP14",
        fixture: "tests/fixtures/mpp/mpp14-nested.mpp",
        status: "synthetic-unverified-provenance",
        proof: "mpp_reader_integration::mpp14_fixture_reads_through_decoder_handler_persist_restart_and_reference_xml",
    },
    MppAuthoringBuild {
        authoring_build: "Synthetic MPP14 fixture for the shared 2010-2024 table layout (Microsoft Project desktop authoring not yet proven)",
        application_string: "Microsoft.Project 14.0+|16.0+",
        format_string: "MSProject.MPP14",
        generation: "MPP14",
        fixture: "tests/fixtures/mpp/mpp14-nested.reference.xml",
        status: "synthetic-unverified-provenance",
        proof: "generation comes from the container format string and /   114 storage, never from the upload filename or product branding",
    },
];

/// Human-readable authoring-build proof list for logs and support reports.
pub(super) fn authoring_build_summary() -> String {
    MPP_AUTHORING_BUILD_MATRIX
        .iter()
        .map(|entry| {
            format!(
                "{} [{} / {} / {}: {} via {} ({})]",
                entry.authoring_build,
                entry.generation,
                entry.application_string,
                entry.format_string,
                entry.status,
                entry.fixture,
                entry.proof
            )
        })
        .collect::<Vec<_>>()
        .join("; ")
}

pub(super) const MPP_SUPPORT_MATRIX: &[MppVersionSupport] = &[
    MppVersionSupport {
        id: "MPP12",
        product: "Project 2007",
        status: "unsupported",
        read: false,
        write: false,
        note: "Save as Project XML",
    },
    MppVersionSupport {
        id: "MPP14",
        product: "Project 2010 and later",
        status: "supported",
        read: true,
        write: false,
        note: "Direct read; Project XML export (native write not verified)",
    },
    MppVersionSupport {
        id: "MPP15",
        product: "Project 2013",
        status: "unsupported",
        read: false,
        write: false,
        note: "Save as Project XML",
    },
    MppVersionSupport {
        id: "MPP16",
        product: "Project 2016",
        status: "unsupported",
        read: false,
        write: false,
        note: "Save as Project XML",
    },
    MppVersionSupport {
        id: "MPP17",
        product: "Project 2019",
        status: "unsupported",
        read: false,
        write: false,
        note: "Save as Project XML",
    },
    MppVersionSupport {
        id: "MPP18",
        product: "Project 2021",
        status: "unsupported",
        read: false,
        write: false,
        note: "Save as Project XML",
    },
    MppVersionSupport {
        id: "MPP19",
        product: "Project 2024",
        status: "unsupported",
        read: false,
        write: false,
        note: "Save as Project XML",
    },
];

#[cfg(test)]
mod tests {
    use super::{MPP_AUTHORING_BUILD_MATRIX, MPP_SUPPORT_MATRIX};

    #[test]
    fn mpp14_is_the_only_readable_generation_and_none_claim_native_write() {
        assert_eq!(MPP_SUPPORT_MATRIX.len(), 7);
        let supported: Vec<&str> = MPP_SUPPORT_MATRIX
            .iter()
            .filter(|entry| entry.status == "supported")
            .map(|entry| entry.id)
            .collect();
        assert_eq!(supported, vec!["MPP14"]);
        assert!(MPP_SUPPORT_MATRIX
            .iter()
            .all(|entry| !entry.write && !entry.note.contains("Direct write")));
        assert!(MPP_SUPPORT_MATRIX
            .iter()
            .filter(|entry| !entry.read)
            .all(|entry| entry.status == "unsupported" && entry.note == "Save as Project XML"));
    }

    #[test]
    fn authoring_build_matrix_names_the_checked_in_fixture_and_honest_provenance() {
        assert!(!MPP_AUTHORING_BUILD_MATRIX.is_empty());
        assert!(MPP_AUTHORING_BUILD_MATRIX
            .iter()
            .all(|entry| entry.generation == "MPP14"
                && entry.fixture.contains("tests/fixtures/mpp/")
                && !entry.proof.is_empty()));
        assert!(MPP_AUTHORING_BUILD_MATRIX
            .iter()
            .any(|entry| entry.status == "verified"
                && entry.authoring_build.starts_with("Microsoft Project 16.0")
                && entry.fixture.ends_with("mpp14-desktop-delivery.mpp")));
        assert!(MPP_AUTHORING_BUILD_MATRIX
            .iter()
            .any(|entry| entry.status == "synthetic-unverified-provenance"
                && entry.authoring_build.contains("Synthetic")
                && entry.fixture.ends_with("mpp14-nested.mpp")));
    }
}

#[cfg(test)]
#[path = "project_baseline_tests.rs"]
mod project_baseline_tests;
#[cfg(test)]
#[path = "project_baseline_refusal_tests.rs"]
mod project_baseline_refusal_tests;
