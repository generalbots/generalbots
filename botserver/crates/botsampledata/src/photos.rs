//! Deterministic Photos MVP fixture (#4763).
//!
//! The Photos app reads real user-scoped Drive objects, so the fixture keeps
//! the object bytes, Drive metadata rows and client album members on one
//! stable contract.  It is sample-tenant data only; no real user or outbound
//! service is involved.

use uuid::Uuid;

/// Namespace for every Photos fixture identifier.
pub const PHOTOS_FIXTURE_NAMESPACE: Uuid =
    Uuid::from_u128(0x4763_0000_0000_4000_8000_0000_0000_0001);

/// The three small, valid 64×64 PNGs used by the gallery/lightbox/editor and
/// wallpaper flows.  Keeping the bytes inline makes the fixture independent
/// of a filesystem and deterministic across seed runs.
pub const PHOTO_FIXTURES: &[PhotoFixture] = &[
    PhotoFixture {
        key: "sample-blue",
        path: "/photos/sample-blue.png",
        name: "sample-blue.png",
        mime: "image/png",
        bytes: &[
            137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 64,
            0, 0, 0, 64, 1, 3, 0, 0, 0, 144, 167, 227, 157, 0, 0, 0, 3, 80, 76, 84,
            69, 47, 111, 237, 168, 181, 213, 170, 0, 0, 0, 15, 73, 68, 65, 84, 40,
            207, 99, 96, 24, 5, 163, 128, 124, 0, 0, 2, 64, 0, 1, 140, 197, 171, 119,
            0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
        ],
    },
    PhotoFixture {
        key: "sample-orange",
        path: "/photos/sample-orange.png",
        name: "sample-orange.png",
        mime: "image/png",
        bytes: &[
            137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 64,
            0, 0, 0, 64, 1, 3, 0, 0, 0, 144, 167, 227, 157, 0, 0, 0, 3, 80, 76, 84,
            69, 230, 126, 34, 110, 201, 132, 84, 0, 0, 0, 15, 73, 68, 65, 84, 40,
            207, 99, 96, 24, 5, 163, 128, 124, 0, 0, 2, 64, 0, 1, 140, 197, 171, 119,
            0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
        ],
    },
    PhotoFixture {
        key: "sample-green",
        path: "/photos/sample-green.png",
        name: "sample-green.png",
        mime: "image/png",
        bytes: &[
            137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 64,
            0, 0, 0, 64, 1, 3, 0, 0, 0, 144, 167, 227, 157, 0, 0, 0, 3, 80, 76, 84,
            69, 39, 174, 96, 231, 78, 157, 128, 0, 0, 0, 15, 73, 68, 65, 84, 40,
            207, 99, 96, 24, 5, 163, 128, 124, 0, 0, 2, 64, 0, 1, 140, 197, 171, 119,
            0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
        ],
    },
];

#[derive(Debug, Clone, Copy)]
pub struct PhotoFixture {
    pub key: &'static str,
    pub path: &'static str,
    pub name: &'static str,
    pub mime: &'static str,
    pub bytes: &'static [u8],
}

pub const SAMPLE_ALBUM_ID: &str = "album-sample-4763";
pub const SAMPLE_ALBUM_NAME_KEY: &str = "photos-fixture-album";

/// The user bucket name produced by `botdrive::user_scope::get_user_bucket`
/// for the UUID-shaped sample account.
pub fn user_bucket(user_id: Uuid) -> String {
    format!("user-{user_id}")
}

/// The object key used by `/api/files/*` for the sample user's `scope=user`
/// requests.
pub fn object_key(user_id: Uuid, path: &str) -> String {
    format!("users/{user_id}/{}", path.trim_start_matches('/'))
}

/// Stable metadata-row id for one branch/photo pair.
pub fn row_id(branch_id: Uuid, key: &str) -> Uuid {
    Uuid::new_v5(
        &PHOTOS_FIXTURE_NAMESPACE,
        format!("photos:{branch_id}:{key}").as_bytes(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixture_has_three_distinct_valid_pngs() {
        assert_eq!(PHOTO_FIXTURES.len(), 3);
        let mut paths = std::collections::BTreeSet::new();
        for photo in PHOTO_FIXTURES {
            assert!(photo.path.starts_with("/photos/"));
            assert_eq!(photo.mime, "image/png");
            assert!(photo.bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
            assert_eq!(&photo.bytes[16..24], &[0, 0, 0, 64, 0, 0, 0, 64]);
            assert!(paths.insert(photo.path), "duplicate photo path: {}", photo.path);
        }
        assert_eq!(paths.len(), 3);
        assert_ne!(PHOTO_FIXTURES[0].bytes, PHOTO_FIXTURES[1].bytes);
        assert_ne!(PHOTO_FIXTURES[1].bytes, PHOTO_FIXTURES[2].bytes);
    }

    #[test]
    fn object_keys_and_rows_are_deterministic_and_scoped() {
        let branch = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0003);
        let other_branch = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0099);
        let user = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0010);

        assert_eq!(user_bucket(user), format!("user-{user}"));
        for photo in PHOTO_FIXTURES {
            let relative = format!("photos/{}", photo.name);
            let expected = format!("users/{user}/{relative}");
            assert_eq!(object_key(user, photo.path), expected);
            assert_eq!(object_key(user, &relative), expected);
        }
        assert_eq!(row_id(branch, "sample-blue"), row_id(branch, "sample-blue"));
        assert_ne!(
            row_id(branch, "sample-blue"),
            row_id(other_branch, "sample-blue")
        );
        assert_ne!(row_id(branch, "sample-blue"), row_id(branch, "sample-orange"));
    }
}

#[cfg(test)]
#[path = "photos/seed_tests.rs"]
mod seed_tests;
