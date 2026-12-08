//! The single-writer rule for model downloads (#3165), proven on a temp dir.

use super::*;
use std::path::PathBuf;

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("gb-download-lease-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp models dir");
    dir
}

#[test]
fn the_rule_separates_free_busy_and_stale() {
    assert_eq!(decide(None, STALE_AFTER), Decision::Free);

    let alive = Existing {
        owner: "node-a-1".to_string(),
        age_secs: Some(5),
    };
    assert_eq!(decide(Some(&alive), STALE_AFTER), Decision::Busy);

    let stale = Existing {
        owner: "node-a-1".to_string(),
        age_secs: Some(STALE_AFTER.as_secs()),
    };
    assert_eq!(decide(Some(&stale), STALE_AFTER), Decision::Takeover);

    // An unreadable claim is never assumed gone: that is how two writers start.
    let unreadable = Existing {
        owner: "node-b-2".to_string(),
        age_secs: None,
    };
    assert_eq!(decide(Some(&unreadable), STALE_AFTER), Decision::Busy);

    // A timestamp in the future (clocks disagree) is alive too.
    let future = Existing {
        owner: "node-c-3".to_string(),
        age_secs: Some(0),
    };
    assert_eq!(decide(Some(&future), STALE_AFTER), Decision::Busy);
}

#[test]
fn the_second_contender_is_told_who_owns_the_download() {
    let dir = temp_dir("busy");
    let first = acquire(&dir, "qwen.gguf", "node-a-1", STALE_AFTER).expect("first acquire");
    let lease = match first {
        Acquired::Owned(lease) => lease,
        Acquired::Busy { owner, .. } => panic!("the first contender must win, {owner} held it"),
    };
    assert_eq!(lease.owner(), "node-a-1");
    assert_eq!(lease.model_file(), "qwen.gguf");

    match acquire(&dir, "qwen.gguf", "node-b-2", STALE_AFTER).expect("second acquire") {
        Acquired::Busy { owner, age_secs } => {
            assert_eq!(owner, "node-a-1");
            assert_eq!(age_secs, Some(0), "the claim was just written");
        }
        Acquired::Owned(_) => panic!("two processes cannot own the same download"),
    }
    let owned = held();
    assert!(
        owned.contains(&("qwen.gguf".to_string(), "node-a-1".to_string())),
        "the owner reports the claim it holds: {owned:?}"
    );

    // Dropping the lease frees the file for the next attempt immediately.
    drop(lease);
    assert!(
        !held().iter().any(|(file, _)| file == "qwen.gguf"),
        "a released claim is no longer reported"
    );
    match acquire(&dir, "qwen.gguf", "node-b-2", STALE_AFTER).expect("third acquire") {
        Acquired::Owned(lease) => assert_eq!(lease.owner(), "node-b-2"),
        Acquired::Busy { owner, .. } => panic!("a released claim is free, {owner} held it"),
    }
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_claim_left_by_a_dead_replica_is_taken_over() {
    let dir = temp_dir("stale");
    let lock = dir.join("llama.gguf.lock");
    // A claim from a process that died long ago: the timestamp inside the file
    // is the TTL's source, so the test writes an old one.
    std::fs::write(&lock, "node-dead-9\t1\t1-9\n").expect("stale claim");

    // The lease must stay alive: `Lease::drop` releases the claim, which deletes
    // the file this test is about to inspect.
    let acquired = acquire(&dir, "llama.gguf", "node-live-4", STALE_AFTER).expect("takeover");
    match &acquired {
        Acquired::Owned(lease) => assert_eq!(lease.owner(), "node-live-4"),
        Acquired::Busy { owner, .. } => panic!("the stale claim blocks a live node: {owner}"),
    }
    let text = std::fs::read_to_string(&lock).expect("new claim");
    assert!(
        text.starts_with("node-live-4"),
        "the claim names the new owner"
    );
    let leftovers: Vec<_> = std::fs::read_dir(&dir)
        .expect("dir")
        .filter_map(Result::ok)
        .filter(|entry| entry.file_name().to_string_lossy().contains(".stale-"))
        .collect();
    assert!(leftovers.is_empty(), "the taken-over claim is cleaned up");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_non_ascii_owner_and_a_missing_directory_do_not_panic() {
    let missing = std::env::temp_dir().join("gb-download-lease-does-not-exist");
    let _ = std::fs::remove_dir_all(&missing);
    let outcome = acquire(&missing, "x.gguf", "nó-1", STALE_AFTER);
    assert!(
        outcome.is_err(),
        "a missing models directory is an error, not a panic"
    );
}

#[test]
fn a_lease_refresh_keeps_the_claim_alive_without_a_write_per_chunk() {
    let dir = temp_dir("refresh");
    let lease = match acquire(&dir, "m.gguf", "node-a-1", STALE_AFTER).expect("acquire") {
        Acquired::Owned(lease) => lease,
        Acquired::Busy { .. } => panic!("fresh claim"),
    };
    let lock = dir.join("m.gguf.lock");
    let before = std::fs::read_to_string(&lock).expect("claim");
    lease.refresh();
    let after_refresh = std::fs::read_to_string(&lock).expect("claim");
    assert_eq!(
        before, after_refresh,
        "a refresh inside the window is a no-op"
    );
    assert!(claim_age(&after_refresh).is_some());
    let token_before = claim_token(&before);
    assert_eq!(claim_token(&after_refresh), token_before);
    let _ = std::fs::remove_dir_all(dir);
}
