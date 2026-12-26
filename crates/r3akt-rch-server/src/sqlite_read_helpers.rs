//! Blocking SQLite read offload and cached SPA index rendering helpers.

use super::{ApiError, AppState, RchSqliteStore, root_relative_spa_index_assets};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::SystemTime;

/// Runs a read-only `RchSqliteStore` closure on Tokio's blocking thread pool,
/// bounded by `AppState::sqlite_blocking_permits`.
pub(super) async fn run_sqlite_read_blocking<T, F>(
    state: &AppState,
    unavailable_message: &'static str,
    operation: F,
) -> Result<T, ApiError>
where
    T: Send + 'static,
    F: FnOnce(&RchSqliteStore) -> Result<T, ApiError> + Send + 'static,
{
    let path = state
        .sqlite_path
        .clone()
        .ok_or_else(|| ApiError::ServiceUnavailable(unavailable_message.to_string()))?;
    let _permit = state
        .sqlite_blocking_permits
        .acquire()
        .await
        .map_err(|error| ApiError::Internal(error.to_string()))?;
    let pool = Arc::clone(&state.store_pool);
    tokio::task::spawn_blocking(move || {
        let store = pool
            .read(path.as_ref())
            .map_err(|error| ApiError::Internal(error.to_string()))?;
        operation(&store)
    })
    .await
    .map_err(|error| ApiError::Internal(error.to_string()))?
}

type SpaIndexCache = HashMap<PathBuf, (Option<SystemTime>, Arc<str>)>;

/// Returns the root-relative SPA `index.html` body, cached by `(path, mtime)` to avoid
/// re-reading and re-allocating on every HTML navigation.
pub(super) fn cached_spa_index_html(ui_dist_path: &Path) -> Result<Arc<str>, ApiError> {
    static CACHE: OnceLock<Mutex<SpaIndexCache>> = OnceLock::new();
    let index_path = ui_dist_path.join("index.html");
    let modified = std::fs::metadata(&index_path)
        .ok()
        .and_then(|meta| meta.modified().ok());
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(guard) = cache.lock()
        && let Some((cached_mtime, cached_body)) = guard.get(&index_path)
        && *cached_mtime == modified
    {
        return Ok(Arc::clone(cached_body));
    }
    let body = std::fs::read_to_string(&index_path).map_err(|error| {
        ApiError::Internal(format!(
            "failed to read UI index at {}: {error}",
            index_path.display()
        ))
    })?;
    let transformed: Arc<str> = Arc::from(root_relative_spa_index_assets(body));
    if let Ok(mut guard) = cache.lock() {
        if guard.len() >= 16 {
            guard.clear();
        }
        guard.insert(index_path, (modified, Arc::clone(&transformed)));
    }
    Ok(transformed)
}
