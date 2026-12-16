#[path = "crates/botcore/build_stamp.rs"]
mod build_stamp;

fn main() {
    if std::path::Path::new("../botui/ui/suite/").exists() {
        println!("cargo:rerun-if-changed=../botui/ui/suite/");
    }
    // #3631 — `embed_migrations!` cannot request a rerun when a migration file
    // is added, so an incremental build would keep a stale embedded list and
    // never see a new migration (e.g. 6.9.60-dashboard-branch-backfill).
    println!("cargo:rerun-if-changed=migrations/");
    println!("cargo:rerun-if-changed=3rdparty.toml");
    println!("cargo:rerun-if-changed=.env.embedded");

    build_stamp::emit();
}
