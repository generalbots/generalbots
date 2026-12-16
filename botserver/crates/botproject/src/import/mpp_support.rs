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
    use super::MPP_SUPPORT_MATRIX;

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
}
