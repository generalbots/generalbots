use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

#[derive(Clone, Copy)]
struct Activity {
    last: Instant,
    active: usize,
    stopping: bool,
}

impl Activity {
    fn is_idle(self, now: Instant, idle: Duration) -> bool {
        self.active == 0 && !self.stopping && now.saturating_duration_since(self.last) > idle
    }
}

fn activity() -> &'static Mutex<HashMap<String, Activity>> {
    static ACTIVITY: OnceLock<Mutex<HashMap<String, Activity>>> = OnceLock::new();
    ACTIVITY.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Held for the duration of foreground work on this instance.
pub struct VmActivity {
    container: String,
    stopping: bool,
}

impl Drop for VmActivity {
    fn drop(&mut self) {
        if let Ok(mut entries) = activity().lock() {
            if let Some(entry) = entries.get_mut(&self.container) {
                if self.stopping {
                    entry.stopping = false;
                } else {
                    entry.active = entry.active.saturating_sub(1);
                    entry.last = Instant::now();
                }
            }
        }
    }
}

pub fn hold_vm_activity(container: &str) -> Result<VmActivity, String> {
    let mut entries = activity().lock().map_err(|_| "VM activity tracker is unavailable")?;
    let entry = entries.entry(container.to_string()).or_insert_with(|| Activity {
        last: Instant::now(),
        active: 0,
        stopping: false,
    });
    if entry.stopping {
        return Err("The idle VM is stopping. Run the project again before reconnecting.".to_string());
    }
    entry.active += 1;
    Ok(VmActivity { container: container.to_string(), stopping: false })
}

pub(super) fn claim_idle_stop(container: &str, idle: Duration) -> Option<VmActivity> {
    static FIRST_SWEEP: OnceLock<Instant> = OnceLock::new();
    let now = Instant::now();
    let startup = *FIRST_SWEEP.get_or_init(|| now);
    let mut entries = activity().lock().ok()?;
    entries.retain(|_, entry| {
        entry.active > 0 || entry.stopping || now.saturating_duration_since(entry.last) <= idle
    });
    let entry = entries.entry(container.to_string()).or_insert(Activity {
        last: startup,
        active: 0,
        stopping: false,
    });
    if !entry.is_idle(now, idle) {
        return None;
    }
    entry.stopping = true;
    Some(VmActivity { container: container.to_string(), stopping: true })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_inactive_instances_older_than_the_budget_can_stop() {
        let start = Instant::now();
        let elapsed = start + Duration::from_secs(600);
        let budget = Duration::from_secs(300);
        let idle = Activity { last: start, active: 0, stopping: false };
        assert!(idle.is_idle(elapsed, budget));
        assert!(!Activity { active: 1, ..idle }.is_idle(elapsed, budget));
        assert!(!Activity { stopping: true, ..idle }.is_idle(elapsed, budget));
        assert!(!Activity { last: elapsed - Duration::from_secs(1), ..idle }.is_idle(elapsed, budget));
    }
}
