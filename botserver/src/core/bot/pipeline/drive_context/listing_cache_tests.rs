use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use super::*;

fn doc(relative: &str) -> IndexedDoc {
    IndexedDoc {
        key: format!("beiner.gbdrive/{relative}"),
        relative: relative.to_string(),
    }
}

fn limits(max_entries: usize, max_bytes: usize) -> CacheLimits {
    CacheLimits {
        max_entries,
        max_bytes,
        ttl: Duration::from_secs(60),
        jitter: Duration::ZERO,
    }
}

fn listing(name: &str) -> Arc<Vec<IndexedDoc>> {
    Arc::new(vec![doc(name)])
}

#[test]
fn the_cache_never_holds_more_entries_than_its_bound() {
    let cache = ListingCache::new(limits(4, 1_000_000));
    for index in 0..10 {
        cache.insert(&format!("bucket/prefix{index}/"), listing("nota.md"));
    }
    let metrics = cache.metrics();
    assert_eq!(metrics.entries, 4, "the entry cap holds");
    assert_eq!(metrics.evicted, 6, "the overflow was evicted");
    assert!(metrics.bytes <= 1_000_000);
}

#[test]
fn the_cache_never_retains_more_bytes_than_its_bound() {
    let cache = ListingCache::new(limits(100, 2_000));
    let filler = "x".repeat(60);
    for index in 0..40 {
        let docs: Vec<IndexedDoc> = (0..5)
            .map(|name| doc(&format!("pasta{index}/arquivo{name}-{filler}.md")))
            .collect();
        cache.insert(&format!("bucket/{index}/"), Arc::new(docs));
    }
    let metrics = cache.metrics();
    assert!(
        metrics.bytes <= 2_000,
        "retained {} bytes over a 2 000 byte cap",
        metrics.bytes
    );
    assert!(metrics.entries < 40, "the byte cap evicted entries");
    assert!(metrics.evicted > 0);
}

#[test]
fn an_oversized_listing_is_not_retained() {
    let cache = ListingCache::new(limits(8, 100));
    cache.insert("bucket/grande/", listing("pasta/arquivo-com-nome-longo.md"));
    let metrics = cache.metrics();
    assert_eq!(metrics.entries, 0, "one huge tree never pins the cache");
    assert_eq!(metrics.oversized, 1);
    assert_eq!(metrics.bytes, 0);
}

#[tokio::test]
async fn an_oversized_listing_still_reaches_the_prompt() {
    let cache = ListingCache::new(limits(8, 100));
    let listed = cache
        .get_or_fetch("bucket/grande/", || async {
            Ok(vec![doc("pasta/arquivo-com-nome-longo.md")])
        })
        .await;
    assert_eq!(listed.len(), 1, "the caller still gets its documents");
    assert_eq!(cache.metrics().entries, 0, "it is just not kept");
}

#[test]
fn eviction_drops_the_least_recently_used_listing() {
    let cache = ListingCache::new(limits(2, 1_000_000));
    cache.insert("a", listing("a.md"));
    cache.insert("b", listing("b.md"));
    assert!(cache.fresh("a").is_some(), "a was just used");
    cache.insert("c", listing("c.md"));
    assert!(cache.fresh("a").is_some(), "the used listing survives");
    assert!(cache.fresh("b").is_none(), "the unused listing went first");
    assert!(cache.fresh("c").is_some());
}

#[test]
fn a_missing_key_has_no_listing() {
    let cache = ListingCache::new(limits(4, 1_000_000));
    assert!(cache.fresh("bucket/unknown/").is_none());
    assert_eq!(cache.metrics().entries, 0);
}

#[tokio::test]
async fn a_warm_listing_is_a_hit_and_skips_the_object_store() {
    let cache = ListingCache::new(limits(4, 1_000_000));
    let fetches = Arc::new(AtomicU64::new(0));
    let fetch = |fetches: Arc<AtomicU64>| {
        move || {
            let fetches = fetches.clone();
            async move {
                fetches.fetch_add(1, Ordering::SeqCst);
                Ok(vec![doc("relatorio.md")])
            }
        }
    };
    let cold = cache
        .get_or_fetch("bucket/p/", fetch(fetches.clone()))
        .await;
    let warm = cache
        .get_or_fetch("bucket/p/", fetch(fetches.clone()))
        .await;
    assert_eq!(cold.len(), 1);
    assert_eq!(warm.len(), 1);
    assert_eq!(fetches.load(Ordering::SeqCst), 1, "listed once");
    let metrics = cache.metrics();
    assert_eq!(metrics.hit, 1);
    assert_eq!(metrics.miss, 1);
    assert_eq!(metrics.fetch, 1);
}

#[tokio::test]
async fn an_expired_listing_is_listed_again() {
    let cache = ListingCache::new(CacheLimits {
        max_entries: 4,
        max_bytes: 1_000_000,
        ttl: Duration::from_millis(30),
        jitter: Duration::ZERO,
    });
    let fetches = Arc::new(AtomicU64::new(0));
    let fetch = |fetches: Arc<AtomicU64>| {
        move || {
            let fetches = fetches.clone();
            async move {
                fetches.fetch_add(1, Ordering::SeqCst);
                Ok(vec![doc("relatorio.md")])
            }
        }
    };
    cache
        .get_or_fetch("bucket/p/", fetch(fetches.clone()))
        .await;
    tokio::time::sleep(Duration::from_millis(60)).await;
    cache
        .get_or_fetch("bucket/p/", fetch(fetches.clone()))
        .await;
    assert_eq!(fetches.load(Ordering::SeqCst), 2, "the entry expired");
    assert_eq!(cache.metrics().expired, 1);
}

#[tokio::test]
async fn a_failed_listing_is_not_cached() {
    let cache = ListingCache::new(limits(4, 1_000_000));
    let failed = cache
        .get_or_fetch("bucket/p/", || async { Err(String::from("store down")) })
        .await;
    assert!(failed.is_empty(), "no documents on a failed listing");
    let metrics = cache.metrics();
    assert_eq!(metrics.failed, 1);
    assert_eq!(
        metrics.entries, 0,
        "an outage is not cached as an empty tree"
    );
}

#[tokio::test]
async fn concurrent_cold_lookups_share_one_listing() {
    const CALLERS: usize = 16;
    let cache = Arc::new(ListingCache::new(limits(8, 1_000_000)));
    let fetches = Arc::new(AtomicU64::new(0));
    let tasks: Vec<_> = (0..CALLERS)
        .map(|_| {
            let cache = cache.clone();
            let fetches = fetches.clone();
            tokio::spawn(async move {
                cache
                    .get_or_fetch("bucket/p/", || {
                        let fetches = fetches.clone();
                        async move {
                            fetches.fetch_add(1, Ordering::SeqCst);
                            tokio::time::sleep(Duration::from_millis(50)).await;
                            Ok(vec![doc("relatorio.md")])
                        }
                    })
                    .await
                    .len()
            })
        })
        .collect();
    let sizes = futures::future::join_all(tasks).await;
    for size in sizes {
        assert_eq!(size.ok(), Some(1), "every caller got the listing");
    }
    assert_eq!(
        fetches.load(Ordering::SeqCst),
        1,
        "one object-store listing for every waiting turn"
    );
    let metrics = cache.metrics();
    assert_eq!(metrics.fetch, 1);
    assert_eq!(metrics.coalesced, (CALLERS - 1) as u64, "the rest waited");
    assert_eq!(metrics.entries, 1);
}

#[test]
fn entries_expire_at_staggered_instants() {
    let cache = ListingCache::new(CacheLimits {
        max_entries: 8,
        max_bytes: 1_000_000,
        ttl: Duration::from_secs(60),
        jitter: Duration::from_secs(20),
    });
    let mut instants = std::collections::BTreeSet::new();
    for index in 0..200 {
        let ttl = cache.ttl_for(&format!("bucket/prefix{index}/"));
        assert!(ttl <= Duration::from_secs(60), "never longer than the ttl");
        assert!(
            ttl >= Duration::from_secs(40),
            "never shorter than ttl - jitter"
        );
        instants.insert(ttl.as_millis());
    }
    assert!(
        instants.len() > 20,
        "a burst must not share one expiry instant ({} seen)",
        instants.len()
    );
}

#[test]
fn a_key_keeps_its_own_expiry_instant() {
    let cache = ListingCache::new(CacheLimits {
        max_entries: 8,
        max_bytes: 1_000_000,
        ttl: Duration::from_secs(60),
        jitter: Duration::from_secs(20),
    });
    assert_eq!(cache.ttl_for("bucket/a/"), cache.ttl_for("bucket/a/"));
    assert!(!cache.ttl_for("bucket/a/").is_zero());
}

#[test]
fn a_cache_without_jitter_expires_every_entry_together() {
    let cache = ListingCache::new(limits(8, 1_000_000));
    for key in ["bucket/a/", "bucket/b/", "bucket/c/"] {
        assert_eq!(cache.ttl_for(key), Duration::from_secs(60));
    }
}
