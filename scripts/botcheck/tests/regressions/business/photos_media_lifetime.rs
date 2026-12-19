//! Offline Rust botcheck regression for #4410 (Photos gallery lifetime).
//!
//! Reads the shipped Photos sources only: no Node, Python, browser or server
//! is started. The contracts cover queued download cancellation, generation
//! ownership, per-root object URL cleanup, retained previews/wallpapers and
//! the #3960 lightbox request ordering.

use std::fs;
use std::path::{Path, PathBuf};

fn repo(relative: &str) -> String {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
    let path = root.join(relative);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("cannot read {relative}: {error}"))
}

fn contains(source: &str, needle: &str, label: &str) {
    assert!(source.contains(needle), "{label}: missing `{needle}`");
}

fn absent(source: &str, needle: &str, label: &str) {
    assert!(!source.contains(needle), "{label}: unexpected `{needle}`");
}

fn before(source: &str, first: &str, second: &str, label: &str) {
    let a = source.find(first).unwrap_or_else(|| panic!("{label}: missing `{first}`"));
    let b = source.find(second).unwrap_or_else(|| panic!("{label}: missing `{second}`"));
    assert!(a < b, "{label}: `{first}` must precede `{second}`");
}

#[test]
fn photos_disposal_invalidates_generation_stops_queue_and_aborts_reads() {
    let photos = repo("botui/ui/suite/photos/photos.js");

    contains(&photos, "const CONCURRENCY = 4;", "concurrency cap preserved");
    contains(&photos, "function ownsTile(tile, generation)", "tile ownership helper");
    contains(
        &photos,
        "tile.dataset.gbPhotosGeneration === String(generation)",
        "ownership checks the tile generation",
    );
    contains(&photos, "tile.isConnected !== false", "detached tiles are rejected");

    let dispose = photos
        .split("function disposeGallery()")
        .nth(1)
        .and_then(|tail| tail.split("function t(key, fallback, params)").next())
        .unwrap_or("");
    before(dispose, "listingGeneration += 1;", "teardownObserver();", "dispose invalidates generation first");
    before(dispose, "teardownObserver();", "loadQueue = [];", "dispose disconnects observer before dropping queue");
    before(dispose, "loadQueue = [];", "media.abortAll(\"gallery\");", "dispose drops queue before aborting reads");
    before(dispose, "media.abortAll(\"gallery\");", "media.clearUrls();", "dispose aborts reads before releasing URLs");
    contains(dispose, "root.gbPhotosLightbox.close()", "dispose closes the lightbox");
    before(dispose, "root.gbPhotosLightbox.close()", "media.clearUrls();", "lightbox closes before URL release");
    contains(dispose, "media.clearTempUrls();", "dispose releases temporary preview URLs");
    contains(dispose, "if (disposed) return;", "disposer is idempotent");

    contains(&photos, "if (disposed) { loadQueue = []; return; }", "pump drops work after disposal");
    contains(&photos, "media.makeController(\"gallery\")", "gallery owns its controllers");
    contains(&photos, "media.abortAll(\"gallery\")", "gallery aborts only its own scope");

    let load_tile = photos
        .split("async function loadTile(tile, generation)")
        .nth(1)
        .and_then(|tail| tail.split("async function openLightbox").next())
        .unwrap_or("");
    before(load_tile, "await media.fetchImageBlob", "URL.createObjectURL", "download completes before URL creation");
    before(load_tile, "URL.createObjectURL", "media.setUrl(path, url, generation)", "URL is validated before map insert");
    contains(load_tile, "media.trackUrl(url);", "late URL is tracked before validation");
    contains(load_tile, "media.revokeUrl(url);", "late URL is revoked without touching replacements");
    contains(load_tile, "media.revokeUrlFor(path, generation);", "stale insertion is removed by root");
    contains(load_tile, "ownsTile(tile, generation)", "completion verifies tile ownership");
    contains(load_tile, "!(err && err.name === \"AbortError\")", "canceled tile read is silent");

    contains(&photos, "function blobUrlFor(path, name, owner)", "explicit owner for persistent reads");
    contains(
        &photos,
        "persistent ? String(owner) : listingGeneration",
        "wallpaper reads are not tied to the gallery generation",
    );
    contains(
        &photos,
        "const scope = persistent ? String(owner) : \"gallery\";",
        "persistent and gallery reads have separate abort scopes",
    );
}

#[test]
fn photos_media_store_owns_url_roots_temp_previews_and_retention() {
    let store = repo("botui/ui/suite/photos/modules/09_media_store.js");
    let markup = repo("botui/ui/suite/photos/photos.html");

    before(&markup, "/suite/photos/modules/09_media_store.js", "/suite/photos/photos.js",
        "media store loads before the gallery");
    contains(&store, "authHeaders: authHeaders,", "gallery store exposes listing auth headers");
    contains(&store, "const revoked = new Set();", "revocation is tracked per URL");
    contains(&store, "function trackUrl(url)", "created URLs are tracked");
    contains(&store, "if (revoked.has(url) && !owned.has(url)) return;", "an owned URL is revoked once");
    contains(&store, "revoked.add(url);", "revocation recorded before release");
    contains(&store, "function releaseOrRetain(url)", "shared release keeps live consumers");
    contains(&store, "function pruneRetained()", "retained URLs can be swept once unused");
    contains(&store, "function pruneRetainedUrls()", "module-level sweep for wallpaper changes");
    contains(&store, "function retainUrl(url, owner)", "external consumers can retain a URL");
    contains(&store, "function releaseUrl(url, owner)", "external consumers release their URL");

    contains(&store, "function rootKey(root)", "URLs are keyed by root");
    contains(&store, "function scopeKey(owner)", "requests are keyed by abort scope");
    contains(&store, "const pendingKey = rk + \"\\u0000\" + scope;", "pending reads are root-scoped");
    contains(&store, "const scope = scopeKey(owner);", "urlFor keeps a distinct owner scope");
    contains(&store, "const existing = getUrl(key, root);", "existing URLs respect the root");
    contains(&store, "if (existingPending && existingPending.active) return existingPending.promise;",
        "two readers of the same file share one read");
    contains(&store, "if (!record.active) throw abortError();", "aborted pending read cannot be stored");
    contains(&store, "if (typeof isCurrent === \"function\" && !isCurrent(root)) {",
        "late result checked before storing");
    contains(&store, "revokeUrl(url);", "late created URL is revoked");
    contains(&store, "throw abortError();", "late result is a silent abort");
    contains(&store, "setUrl(key, url, root);", "result is stored under its own root");
    contains(&store, "const entries = new Set(roots.values());", "scoped cleanup dedupes URLs");
    contains(&store, "if (value === url) roots.delete(rk);", "pruning only removes its own URL");
    contains(&store, "if (previous && previous !== url) {", "replacement only releases previous root URL");

    contains(&store, "function addTempUrl(url)", "temporary previews are tracked");
    contains(&store, "function releaseTempUrl(url)", "temporary previews release once");
    contains(&store, "function clearTempUrls()", "disposal clears temporary previews");
    contains(&store, "retainedUrl(url)", "release checks live consumers");
    contains(&store, "wallpapers.activePhotoUrl() === url", "active wallpaper is retained");
    contains(&store, "editor.usesUrl(url)", "live editor URL is retained");
    contains(&store, "function documentUsesUrl(url)", "other live previews keep their URL");
    contains(&store, "if (node.closest && node.closest(\"#photosGrid\")) return false;",
        "gallery-owned tiles never pin their own URL");
    contains(&store, "persistentUrls.add(url);", "persistent wallpaper URLs can be pruned later");
    contains(&store, "persistentUrls.delete(url);", "released persistent URL leaves tracking");

    let editor = repo("botui/ui/suite/photos/photos-editor.js");
    contains(&editor, "usesUrl: function (url)", "editor exposes live URL usage");

    let wallpapers = repo("botui/ui/suite/photos/modules/01_wallpapers.js");
    contains(&wallpapers, "blobUrlFor(photo.path, photo.name, \"wallpaper\")",
        "wallpaper restore uses the persistent media scope");
    let wallpaper_restore = wallpapers
        .split("function restorePhoto()")
        .nth(1)
        .and_then(|tail| tail.split("function init()").next())
        .unwrap_or("");
    before(wallpaper_restore, "paintPhoto(", "pruneRetainedUrls();", "wallpaper prunes old retained URL after paint");
    let wallpaper_apply = wallpapers
        .split("function applyWallpaper(")
        .nth(1)
        .and_then(|tail| tail.split("function writePhotoPreference").next())
        .unwrap_or("");
    before(wallpaper_apply, "clearPhotoPaint();", "pruneRetainedUrls();", "builtin wallpaper releases old photo URL");
    absent(&wallpapers, "blobUrlFor(photo.path, photo.name).then", "wallpaper never uses a gallery-scoped read");
}

#[test]
fn photos_lightbox_keeps_request_order_and_silent_cancellation() {
    let lightbox = repo("botui/ui/suite/photos/modules/02_lightbox.js");
    let photos = repo("botui/ui/suite/photos/photos.js");

    contains(&lightbox, "var request = ++previewRequest;", "each lightbox open gets a request token");
    contains(&lightbox, "if (request !== previewRequest || !lightbox.isConnected) return;",
        "late lightbox result keeps the newer request");
    contains(&lightbox, "if ((err && err.name === \"AbortError\") || request !== previewRequest || !lightbox.isConnected) return;",
        "canceled lightbox read is silent");
    contains(&lightbox, "var onKeydown = function (event)", "keydown handler has a disposer reference");
    contains(&lightbox, "document.removeEventListener(\"keydown\", onKeydown);",
        "disposal removes the lightbox keydown listener");
    contains(&lightbox, "pruneRetainedUrls();", "closing or switching the preview sweeps retained URLs");
    before(&lightbox, "img.removeAttribute(\"src\");", "root.gbPhotos.releaseTempUrl();",
        "close drops the image before releasing its temp URL");

    contains(&photos, "if (existing) {", "lightbox fallback reuses the gallery thumbnail URL");
    contains(&photos, "media.getUrl(path, generation)", "thumbnail reuse is root-scoped");
    contains(&photos, "media.releaseTempUrl(url);", "late fallback preview releases its temporary URL");
}
