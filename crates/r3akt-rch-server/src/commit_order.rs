//! Order between database commits and the in-memory projections that follow them.
use super::{ApiError, AppState};
use std::cell::Cell;
use std::sync::{MutexGuard, RwLock, RwLockReadGuard, RwLockWriteGuard};

thread_local! {
    static HELD: Cell<bool> = const { Cell::new(false) };
}

/// Held by a writer from its first look at a projection until it has published its commit, so
/// writers publish in commit order. Readers never wait for it: a projection's own write lock is
/// taken only after the commit, for the update itself.
pub(super) struct CommitOrder<'a> {
    _guard: MutexGuard<'a, ()>,
}

impl Drop for CommitOrder<'_> {
    fn drop(&mut self) {
        HELD.set(false);
    }
}

pub(super) fn begin(state: &AppState) -> Result<CommitOrder<'_>, ApiError> {
    // Taking it twice on one thread would hang the hub; report the mistake instead.
    if HELD.get() {
        return Err(ApiError::Internal(
            "projection commit started inside another one".into(),
        ));
    }
    let guard = state
        .commit_order
        .lock()
        .map_err(|error| ApiError::Internal(error.to_string()))?;
    HELD.set(true);
    Ok(CommitOrder { _guard: guard })
}

pub(super) fn read<T>(projection: &RwLock<T>) -> Result<RwLockReadGuard<'_, T>, ApiError> {
    projection
        .read()
        .map_err(|error| ApiError::Internal(error.to_string()))
}

pub(super) fn write<T>(projection: &RwLock<T>) -> Result<RwLockWriteGuard<'_, T>, ApiError> {
    projection
        .write()
        .map_err(|error| ApiError::Internal(error.to_string()))
}
