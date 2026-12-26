//! Scalar copies of values that receipts and directory searches would otherwise dig out of payloads.
use super::{RchCoreError, RchSqliteStore, sqlite_identity_directory, sqlite_table_has_column};

impl RchSqliteStore {
    pub(super) fn migrate_projection_columns(&self) -> Result<(), RchCoreError> {
        const APPLIED: &str = "SELECT EXISTS(SELECT 1 FROM rch_schema_migrations WHERE version=12)";
        if self.connection.query_row(APPLIED, [], |row| row.get(0))? {
            return Ok(());
        }
        self.backup_before_migration(12)?;
        let transaction = rusqlite::Transaction::new_unchecked(
            &self.connection,
            rusqlite::TransactionBehavior::Immediate,
        )?;
        if transaction.query_row(APPLIED, [], |row| row.get(0))? {
            return Ok(());
        }
        transaction.execute_batch(
            "ALTER TABLE rch_broker_dispatch ADD COLUMN destination TEXT;
             UPDATE rch_broker_dispatch SET destination=json_extract(payload,'$.request.destination')
                WHERE json_valid(payload);",
        )?;
        if !sqlite_table_has_column(&transaction, "rch_identity_directory", "destinations")? {
            transaction.execute_batch(
                "ALTER TABLE rch_identity_directory ADD COLUMN destinations TEXT;",
            )?;
        }
        sqlite_identity_directory::create_triggers(&transaction)?;
        transaction.execute_batch(
            "UPDATE rch_identity_directory SET destinations=(
                SELECT group_concat(a.normalized_destination_hash,char(10))
                FROM rch_identity_announces a WHERE a.directory_owner=rch_identity_directory.identity);",
        )?;
        transaction.execute(
            "INSERT INTO rch_schema_migrations VALUES(12,'delivery and directory destinations',?1)",
            [super::utc_now_ms()],
        )?;
        transaction.execute(
            "INSERT OR REPLACE INTO rch_settings VALUES('schema_version','12')",
            [],
        )?;
        transaction.commit()?;
        Ok(())
    }
}
