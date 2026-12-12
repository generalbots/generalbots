use super::*;

impl MemoryStats {
pub fn current() -> Self {
let (rss, virt) = get_process_memory().unwrap_or((0, 0));
Self {
rss_bytes: rss,
anon_rss_bytes: Self::anon_rss_bytes().unwrap_or(rss),
virtual_bytes: virt,
timestamp: Instant::now(),
}
}

/// Anonymous resident memory from `/proc/self/status` (`RssAnon`).
///
/// Total RSS includes code pages of the large debug executable, which grow as
/// more of the binary is faulted in and look like a leak. Linux reports heap
/// growth separately, which is what the leak detector should watch.
fn anon_rss_bytes() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let line = status.lines().find(|line| line.starts_with("RssAnon:"))?;
    let kb: u64 = line.split_whitespace().nth(1)?.parse().ok()?;
    Some(kb.saturating_mul(1024))
}


pub fn format_bytes(bytes: u64) -> String {
    const KB: u64 = 1024;
    const MB: u64 = KB * 1024;
    const GB: u64 = MB * 1024;

    if bytes >= GB {
        format!("{:.2} GB", bytes as f64 / GB as f64)
    } else if bytes >= MB {
        format!("{:.2} MB", bytes as f64 / MB as f64)
    } else if bytes >= KB {
        format!("{:.2} KB", bytes as f64 / KB as f64)
    } else {
        format!("{} B", bytes)
    }
}

pub fn log(&self) {
    info!(
        "[MEMORY] RSS={} (anon {}), Virtual={}",
        Self::format_bytes(self.rss_bytes),
        Self::format_bytes(self.anon_rss_bytes),
        Self::format_bytes(self.virtual_bytes),
    );
}

}
