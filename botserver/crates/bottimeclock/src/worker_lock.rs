//! Serialize punch validation, task switches and reconciliation in this gateway.
//! Hold the guard before reading the current day, including across midnight.
//! A fixed number of stripes bounds memory even for abandoned employee IDs.
use std::hash::{BuildHasher, RandomState};
use std::sync::{LazyLock, Mutex, MutexGuard};
use uuid::Uuid;

static HASHER: LazyLock<RandomState> = LazyLock::new(RandomState::new);
static LOCKS: [Mutex<()>; 1024] = [const { Mutex::new(()) }; 1024];

fn stripe(branch: Uuid, employee: Uuid) -> &'static Mutex<()> {
    let key = HASHER.hash_one((branch, employee));
    &LOCKS[(key % LOCKS.len() as u64) as usize]
}

pub(crate) fn acquire(branch: Uuid, employee: Uuid) -> MutexGuard<'static, ()> {
    // No in-memory state survives a panic. The next request reads the DB again.
    stripe(branch, employee).lock().unwrap_or_else(|e| e.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn punch_and_task_switch_share_the_same_worker_lock() {
        let branch = Uuid::from_u128(4531);
        let employee = Uuid::from_u128(1);
        let punch = acquire(branch, employee);
        std::thread::scope(|scope| {
            scope.spawn(|| assert!(stripe(branch, employee).try_lock().is_err()));
        });
        drop(punch);
        assert!(stripe(branch, employee).try_lock().is_ok());
    }
}
