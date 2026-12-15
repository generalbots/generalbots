use super::*;
use std::fs;
use std::path::PathBuf;

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> std::io::Result<Self> {
        let dir = std::env::temp_dir().join(format!("gb-editor-test-{}", Uuid::new_v4()));
        fs::create_dir(&dir)?;
        Ok(Self(dir))
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn operation(sequence: u64, start: usize, end: usize, insert: &str) -> Edit {
    Edit { sequence, start, end, insert: insert.into() }
}

#[test]
fn writes_require_the_next_sequence_current_revision_and_write_access() {
    let mut client = Client {
        name: "Fixture".into(), sequence: 0, present: true, writing: true, seen: Instant::now(),
    };
    let first = operation(1, 0, 1, "b");
    let second = operation(2, 0, 1, "c");
    assert!(client.accepts(&first, "r1", Some("r1"), true));
    assert!(!client.accepts(&second, "r1", Some("r1"), true));
    assert!(!client.accepts(&first, "r1", Some("old"), true));
    assert!(!client.accepts(&first, "r1", Some("r1"), false));
    client.sequence = 1;
    assert!(!client.accepts(&first, "r2", Some("r2"), true));
    assert!(client.accepts(&second, "r2", Some("r2"), true));
}

#[test]
fn validates_utf16_operations_and_relative_paths() {
    assert_eq!(disk::apply_edit("a🐝c", &operation(1, 1, 3, "é")).as_deref(), Some("aéc"));
    assert!(disk::apply_edit("a🐝c", &operation(1, 2, 3, "")).is_none());
    assert!(disk::apply_edit("a🐝c", &operation(1, 4, 3, "")).is_none());
    assert!(disk::apply_edit("a🐝c", &operation(1, 0, 1, "\0")).is_none());
    assert!(valid_path("config/settings.json"));
    for path in ["/config", "config/../settings", "config\\settings", ".git/HEAD"] {
        assert!(!valid_path(path));
    }
}

#[test]
fn an_accepted_revision_persists_and_a_moved_file_is_never_recreated() -> Result<(), Box<dyn std::error::Error>> {
    let fixture = Fixture::new()?;
    let original = fixture.0.join("test.txt");
    fs::write(&original, b"alpha\r\nbeta\r\n")?;
    let first = disk::Snapshot::read(&original).map_err(|status| status.to_string())?;
    assert_eq!(first.content, "alpha\nbeta\n");
    let saved = first.replace(&original, "revised\nbeta\n".into()).map_err(|status| status.to_string())?;
    assert_eq!(fs::read(&original)?, b"revised\r\nbeta\r\n");
    let third_client = disk::Snapshot::read(&original).map_err(|status| status.to_string())?;
    assert_eq!(third_client.revision, saved.revision);
    assert_eq!(third_client.content, "revised\nbeta\n");
    let renamed = fixture.0.join("renamed.txt");
    fs::rename(&original, &renamed)?;
    assert_eq!(saved.replace(&original, "offline edit".into()).err(), Some(StatusCode::NOT_FOUND));
    assert!(!original.exists());
    assert_eq!(fs::read(&renamed)?, b"revised\r\nbeta\r\n");
    fs::write(&original, b"\0\xff")?;
    assert_eq!(disk::Snapshot::read(&original).err(), Some(StatusCode::UNSUPPORTED_MEDIA_TYPE));
    Ok(())
}
