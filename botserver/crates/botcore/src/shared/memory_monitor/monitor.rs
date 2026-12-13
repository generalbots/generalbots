use super::*;

/// Ask mimalloc to release free pages back to the OS.
///
/// Mimalloc keeps freed arenas in its thread caches. Under steady Drive and
/// IMAP churn that shows up as slowly growing `RssAnon` even though the live
/// heap is flat. A forced collect returns those pages; the leak detector is
/// re-based afterwards so the drop is not reported as a new baseline (#3337).
#[cfg(feature = "jemalloc")]
fn purge_allocator() {
    unsafe extern "C" {
        fn mi_collect(force: bool);
    }
    let before = MemoryStats::current();
    // SAFETY: `mi_collect` is mimalloc's public, thread-safe collector and is
    // linked by the `mimalloc` crate whenever this feature is enabled.
    unsafe { mi_collect(true) };
    let after = MemoryStats::current();
    info!(
        "[MEMORY] mimalloc purge: anon {} -> {}, RSS {} -> {}",
        MemoryStats::format_bytes(before.anon_rss_bytes),
        MemoryStats::format_bytes(after.anon_rss_bytes),
        MemoryStats::format_bytes(before.rss_bytes),
        MemoryStats::format_bytes(after.rss_bytes),
    );
}

#[cfg(not(feature = "jemalloc"))]
fn purge_allocator() {}

pub fn start_memory_monitor(interval_secs: u64, warn_threshold_mb: u64) {
let detector = LeakDetector::new(warn_threshold_mb, 5);
let purge_every = std::env::var("MIMALLOC_PURGE_INTERVAL_SECS")
    .ok()
    .and_then(|value| value.parse::<u64>().ok())
    .unwrap_or(300);
let mut last_purge = Instant::now();


tokio::spawn(async move {
    register_thread("memory-monitor", "monitoring");

    info!(
        "[MONITOR] Started (interval={}s, threshold={}MB)",
        interval_secs, warn_threshold_mb
    );

    let mut prev_rss: u64 = 0;
    let mut tick_count: u64 = 0;

    // First 2 minutes: check every 10 seconds for aggressive tracking
    // After that: use normal interval
    let startup_interval = Duration::from_secs(10);
    let normal_interval = Duration::from_secs(interval_secs);
    let startup_ticks = 12; // 2 minutes of 10-second intervals

    let mut interval = tokio::time::interval(startup_interval);

    loop {
        interval.tick().await;
        tick_count += 1;
        record_thread_activity("memory-monitor");

        let stats = MemoryStats::current();
        let rss_diff = if prev_rss > 0 {
            stats.rss_bytes as i64 - prev_rss as i64
        } else {
            0
        };

        let diff_str = if rss_diff > 0 {
            format!("+{}", MemoryStats::format_bytes(rss_diff as u64))
        } else if rss_diff < 0 {
            format!("-{}", MemoryStats::format_bytes((-rss_diff) as u64))
        } else {
            "±0".to_string()
        };

        trace!(
            "[MONITOR] tick={} RSS={} ({}) Virtual={}",
            tick_count,
            MemoryStats::format_bytes(stats.rss_bytes),
            diff_str,
            MemoryStats::format_bytes(stats.virtual_bytes),
        );

        // Log jemalloc stats every 5 ticks if available
        if tick_count.is_multiple_of(5) {
            log_jemalloc_stats();
        }

        prev_rss = stats.rss_bytes;
        record_component("global");

        if let Some(warning) = detector.check() {
            info!("{}", warning);
            stats.log();
            log_component_stats();
            log_thread_stats();
        }

        if purge_every > 0 && last_purge.elapsed() >= Duration::from_secs(purge_every) {
            purge_allocator();
            detector.reset_baseline();
            last_purge = Instant::now();
        }

        // Switch to normal interval after startup period
        if tick_count == startup_ticks {
            trace!("Switching to normal interval ({}s)", interval_secs);
            interval = tokio::time::interval(normal_interval);
        }
    }
});

}

#[cfg(feature = "monitoring")]
pub fn get_process_memory() -> Option<(u64, u64)> {
let pid = Pid::from_u32(std::process::id());
let mut sys = System::new();
sys.refresh_processes(ProcessesToUpdate::Some(&[pid]), true);


sys.process(pid).map(|p| (p.memory(), p.virtual_memory()))

}

#[cfg(not(feature = "monitoring"))]
pub fn get_process_memory() -> Option<(u64, u64)> {
None
}

pub fn log_process_memory() {
if let Some((rss, virt)) = get_process_memory() {
trace!(
"[PROCESS] RSS={}, Virtual={}",
MemoryStats::format_bytes(rss),
MemoryStats::format_bytes(virt)
);
}
}
