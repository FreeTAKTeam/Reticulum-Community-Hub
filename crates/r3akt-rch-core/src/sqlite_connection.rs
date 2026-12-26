//! `SQLite` connection setup, and reuse of connections across requests.
use super::{
    Connection, Duration, Path, RCH_SQLITE_ADMIN_BUSY_TIMEOUT_MS, RCH_SQLITE_READ_BUSY_TIMEOUT_MS,
    RCH_SQLITE_WRITE_BUSY_TIMEOUT_MS, RchCoreError, RchSqliteConnectionProfile, RchSqliteStore,
};
use rusqlite::{Transaction, TransactionBehavior};

/// About 4 MiB of WAL: far below the 64 MiB guard, without a checkpoint every few commits.
/// Durable stores keep `synchronous = FULL`: the daemon discards an event once RCH acknowledges
/// it, so a commit lost to a power failure (possible with `NORMAL` in WAL mode) would lose it.
pub(super) const WAL_AUTOCHECKPOINT_PAGES: i64 = 1000;
/// Command read sets use several statements per table; rusqlite keeps only 16 by default.
const PREPARED_STATEMENTS: usize = 128;

impl RchSqliteStore {
    /// Opens a write connection to a database that `open` or `open_admin` has already migrated.
    pub fn open_initialized(path: impl AsRef<Path>) -> Result<Self, RchCoreError> {
        let mut connection = Connection::open(path)?;
        configure_sqlite_connection(&mut connection, RchSqliteConnectionProfile::Write)?;
        Ok(Self::wrap(connection))
    }

    /// One snapshot for several reads, which never waits for a writer.
    pub(super) fn read_transaction(&self) -> rusqlite::Result<Transaction<'_>> {
        Transaction::new_unchecked(&self.connection, TransactionBehavior::Deferred)
    }

    /// Whether an idle connection can serve another request: no transaction is left open, and
    /// a writer opened before durable custody was enabled is not still using `NORMAL` commits.
    pub fn is_reusable(&self) -> Result<bool, RchCoreError> {
        if !self.connection.is_autocommit() {
            return Ok(false);
        }
        if self.connection.is_readonly("main")? {
            return Ok(true);
        }
        let durable: bool = self
            .connection
            .prepare_cached("SELECT EXISTS(SELECT 1 FROM rch_broker_profile)")?
            .query_row([], |row| row.get(0))?;
        let synchronous: i64 = self
            .connection
            .query_row("PRAGMA synchronous", [], |row| row.get(0))?;
        Ok(!durable || synchronous == 2)
    }
}

pub(super) fn configure_sqlite_connection(
    connection: &mut Connection,
    profile: RchSqliteConnectionProfile,
) -> Result<(), RchCoreError> {
    let busy_timeout_ms = match profile {
        RchSqliteConnectionProfile::ReadOnly => RCH_SQLITE_READ_BUSY_TIMEOUT_MS,
        RchSqliteConnectionProfile::Write => RCH_SQLITE_WRITE_BUSY_TIMEOUT_MS,
        RchSqliteConnectionProfile::Admin => RCH_SQLITE_ADMIN_BUSY_TIMEOUT_MS,
    };
    connection.busy_timeout(Duration::from_millis(busy_timeout_ms))?;
    connection.execute_batch(
        "PRAGMA foreign_keys = ON;
         PRAGMA temp_store = MEMORY;
         PRAGMA mmap_size = 268435456;",
    )?;
    connection.pragma_update(
        None,
        "cache_size",
        // Pooled readers keep their cache, so a set of them must stay small on a 2 GiB host.
        if profile == RchSqliteConnectionProfile::ReadOnly {
            -8192
        } else {
            -32768
        },
    )?;
    connection.set_prepared_statement_cache_capacity(PREPARED_STATEMENTS);
    match profile {
        RchSqliteConnectionProfile::ReadOnly => {
            connection.execute_batch("PRAGMA query_only = ON;")?;
        }
        RchSqliteConnectionProfile::Write | RchSqliteConnectionProfile::Admin => {
            // Reserve the database when a transaction starts, where the busy timeout applies.
            // One that reads first and then writes fails at once if another writer came between.
            connection.set_transaction_behavior(TransactionBehavior::Immediate);
            connection.execute_batch("PRAGMA journal_mode = WAL;")?;
            let has_profile:bool=connection.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='rch_broker_profile')",[],|row|row.get(0))?;
            let durable = has_profile
                && connection.query_row(
                    "SELECT EXISTS(SELECT 1 FROM rch_broker_profile)",
                    [],
                    |row| row.get::<_, bool>(0),
                )?;
            if durable {
                let writer: i64 = connection.query_row(
                    "SELECT min_writer FROM rch_broker_profile WHERE singleton=1",
                    [],
                    |r| r.get(0),
                )?;
                let native: String =
                    connection.query_row("SELECT sqlite_version()", [], |r| r.get(0))?;
                let version = native
                    .split('.')
                    .map(str::parse::<u32>)
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(|e| RchCoreError::Decode(e.to_string()))?;
                if writer != 1 || version.as_slice() < [3, 51, 3].as_slice() {
                    return Err(RchCoreError::RecoveryRequired(
                        "unsupported durable writer/native SQLite version".into(),
                    ));
                }
                connection.pragma_update(None, "wal_autocheckpoint", WAL_AUTOCHECKPOINT_PAGES)?;
                let page_size: i64 = connection.query_row("PRAGMA page_size", [], |r| r.get(0))?;
                let page_limit = (512 * 1024 * 1024) / page_size;
                connection.pragma_update(None, "max_page_count", page_limit)?;
                let actual: i64 =
                    connection.query_row("PRAGMA max_page_count", [], |r| r.get(0))?;
                if actual > page_limit {
                    return Err(RchCoreError::RecoveryRequired(
                        "existing database exceeds durable page budget".into(),
                    ));
                }
            }
            connection.pragma_update(
                None,
                "synchronous",
                if durable { "FULL" } else { "NORMAL" },
            )?;
        }
    }
    Ok(())
}
