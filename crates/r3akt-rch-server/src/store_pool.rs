//! Idle `SQLite` connections, kept warm between requests.
use r3akt_rch_core::{RchCoreError, RchSqliteStore};
use std::ops::{Deref, DerefMut};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

const MAX_IDLE_READERS: usize = 4;
const MAX_IDLE_WRITERS: usize = 2;

/// Callers never wait here: with nothing idle they open a connection, so nested use cannot
/// deadlock and `SQLite`'s own busy timeout stays the only queue.
#[derive(Default)]
pub(super) struct StorePool {
    idle: Mutex<Idle>,
}

#[derive(Default)]
struct Idle {
    /// Connections checked out before the last `close` are dropped instead of returned.
    generation: u64,
    /// Databases this process has already migrated.
    migrated: Vec<PathBuf>,
    readers: Vec<(PathBuf, RchSqliteStore)>,
    writers: Vec<(PathBuf, RchSqliteStore)>,
}

impl Idle {
    fn stores(&mut self, writer: bool) -> &mut Vec<(PathBuf, RchSqliteStore)> {
        if writer {
            &mut self.writers
        } else {
            &mut self.readers
        }
    }
}

impl StorePool {
    pub(super) fn read(self: &Arc<Self>, path: &Path) -> Result<PooledStore, RchCoreError> {
        self.checkout(path, false)
    }

    pub(super) fn write(self: &Arc<Self>, path: &Path) -> Result<PooledStore, RchCoreError> {
        self.checkout(path, true)
    }

    /// Closes every idle connection now, and those in use as soon as they are returned.
    pub(super) fn close(&self) {
        let mut idle = self.idle();
        let generation = idle.generation + 1;
        let closing = std::mem::replace(
            &mut *idle,
            Idle {
                generation,
                ..Idle::default()
            },
        );
        drop(idle);
        drop(closing);
    }

    fn checkout(self: &Arc<Self>, path: &Path, writer: bool) -> Result<PooledStore, RchCoreError> {
        let (generation, migrated) = loop {
            let mut idle = self.idle();
            let generation = idle.generation;
            let migrated = idle.migrated.iter().any(|known| known == path);
            let stores = idle.stores(writer);
            let Some(index) = stores.iter().rposition(|(owner, _)| owner == path) else {
                break (generation, migrated);
            };
            let (_, store) = stores.swap_remove(index);
            drop(idle);
            match store.is_reusable() {
                Ok(true) => return Ok(self.lend(path, writer, generation, store)),
                Ok(false) => {}
                Err(error) => eprintln!("replacing a pooled SQLite connection: {error}"),
            }
        };
        let store = if !writer {
            RchSqliteStore::open_read_only(path)?
        } else if migrated {
            RchSqliteStore::open_initialized(path)?
        } else {
            let store = RchSqliteStore::open(path)?;
            let mut idle = self.idle();
            if idle.generation == generation && !idle.migrated.iter().any(|known| known == path) {
                idle.migrated.push(path.to_path_buf());
            }
            store
        };
        Ok(self.lend(path, writer, generation, store))
    }

    fn lend(
        self: &Arc<Self>,
        path: &Path,
        writer: bool,
        generation: u64,
        store: RchSqliteStore,
    ) -> PooledStore {
        PooledStore {
            pool: Arc::clone(self),
            path: path.to_path_buf(),
            writer,
            generation,
            store: Some(store),
        }
    }

    /// The lists stay valid even if a holder panicked, so poisoning carries no information.
    fn idle(&self) -> MutexGuard<'_, Idle> {
        self.idle.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// A connection on loan; dropping it makes it available to the next request.
pub(super) struct PooledStore {
    pool: Arc<StorePool>,
    path: PathBuf,
    writer: bool,
    generation: u64,
    /// Empty only while dropping.
    store: Option<RchSqliteStore>,
}

#[allow(
    clippy::expect_used,
    reason = "only `drop` empties the option, and nothing can borrow a value being dropped"
)]
impl Deref for PooledStore {
    type Target = RchSqliteStore;
    fn deref(&self) -> &RchSqliteStore {
        self.store.as_ref().expect("store is present until drop")
    }
}

#[allow(
    clippy::expect_used,
    reason = "only `drop` empties the option, and nothing can borrow a value being dropped"
)]
impl DerefMut for PooledStore {
    fn deref_mut(&mut self) -> &mut RchSqliteStore {
        self.store.as_mut().expect("store is present until drop")
    }
}

impl Drop for PooledStore {
    fn drop(&mut self) {
        let Some(store) = self.store.take() else {
            return;
        };
        let limit = if self.writer {
            MAX_IDLE_WRITERS
        } else {
            MAX_IDLE_READERS
        };
        let mut idle = self.pool.idle();
        if idle.generation == self.generation {
            let stores = idle.stores(self.writer);
            if stores.len() < limit {
                stores.push((std::mem::take(&mut self.path), store));
                return;
            }
        }
        // Closing a connection may checkpoint the WAL; do not make other requests wait for it.
        drop(idle);
        drop(store);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn database() -> (PathBuf, PathBuf) {
        let directory = std::env::temp_dir().join(format!("rch-pool-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&directory).expect("directory");
        let path = directory.join("state.db");
        (directory, path)
    }

    fn idle_counts(pool: &StorePool) -> (usize, usize) {
        let idle = pool.idle();
        (idle.readers.len(), idle.writers.len())
    }

    #[test]
    fn connections_are_reused_capped_and_released_on_close() {
        let (directory, path) = database();
        let pool = Arc::new(StorePool::default());
        for _ in 0..3 {
            drop(pool.write(&path).expect("writer"));
            drop(pool.read(&path).expect("reader"));
        }
        assert_eq!(idle_counts(&pool), (1, 1));

        // Overlapping loans open more connections, but only the cap stays idle.
        let readers = (0..6)
            .map(|_| pool.read(&path).expect("reader"))
            .collect::<Vec<_>>();
        drop(readers);
        assert_eq!(idle_counts(&pool), (MAX_IDLE_READERS, 1));

        let in_use = pool.write(&path).expect("writer in use");
        pool.close();
        assert_eq!(idle_counts(&pool), (0, 0));
        drop(in_use);
        assert_eq!(idle_counts(&pool), (0, 0), "a loan from before the close");
        #[cfg(target_os = "linux")]
        {
            let open = std::fs::read_dir("/proc/self/fd")
                .expect("descriptors")
                .filter_map(|entry| std::fs::read_link(entry.ok()?.path()).ok())
                .filter(|target| target.starts_with(&directory))
                .count();
            assert_eq!(open, 0, "no descriptor outlives the pool's connections");
        }
        std::fs::remove_dir_all(directory).expect("cleanup");
    }

    #[test]
    fn a_failed_open_is_reported_and_not_remembered() {
        let (directory, path) = database();
        let pool = Arc::new(StorePool::default());
        assert!(pool.read(&path).is_err(), "readers do not create databases");
        drop(pool.write(&path).expect("writer"));
        assert!(pool.read(&path).is_ok());
        std::fs::remove_dir_all(directory).expect("cleanup");
    }
}
