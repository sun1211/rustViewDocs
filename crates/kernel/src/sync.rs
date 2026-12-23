//! Locking without poisoning.

use std::sync::{Mutex, MutexGuard, PoisonError};

/// A job that panicked must not make every later lock fail: no guarded section leaves half-made state.
pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
