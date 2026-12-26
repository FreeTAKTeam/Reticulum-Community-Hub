use super::{RchCoreError, RchSqliteStore};
use rusqlite::{TransactionBehavior, params};

// Keeps every identity the directory always lists, whatever its age (see FILTER), and topic
// subscribers. A roster row may name the identity or one of its announced destinations.
const STALE: &str = "SELECT d.identity FROM rch_identity_directory d
    WHERE d.last_heard_ts_ms<?1 AND d.moderated=0 AND d.client_type<>'rem'
      AND NOT EXISTS(SELECT 1 FROM rch_identity_states s WHERE s.directory_identity=d.identity AND s.directory_moderated=1)
      AND NOT EXISTS(SELECT 1 FROM rch_identity_rem_modes m WHERE m.directory_identity=d.identity)
      AND NOT EXISTS(
        SELECT 1 FROM (SELECT d.identity AS hash UNION
            SELECT a.normalized_destination_hash FROM rch_identity_announces a WHERE a.directory_owner=d.identity) h
        WHERE EXISTS(SELECT 1 FROM rch_clients c WHERE c.identity_normalized=h.hash)
           OR EXISTS(SELECT 1 FROM rch_subscribers b WHERE lower(trim(b.node_id))=h.hash)
           OR EXISTS(SELECT 1 FROM rch_team_members t WHERE t.rns_identity_normalized=h.hash)
           OR EXISTS(SELECT 1 FROM rch_team_member_client_links l WHERE l.directory_identity=h.hash)
           OR EXISTS(SELECT 1 FROM rch_member_payload_clients p WHERE p.client_identity=h.hash))
    ORDER BY d.last_heard_ts_ms LIMIT ?2";

impl RchSqliteStore {
    /// Forgets up to `limit` identities last heard before `cutoff_ms` that nothing else refers to.
    /// Returns how many were removed; fewer than `limit` means none are left.
    pub fn prune_stale_identities(
        &mut self,
        cutoff_ms: i64,
        limit: usize,
    ) -> Result<usize, RchCoreError> {
        let limit = i64::try_from(limit).map_err(|e| RchCoreError::Encode(e.to_string()))?;
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let stale = transaction
            .prepare_cached(STALE)?
            .query_map(params![cutoff_ms, limit], |row| row.get::<_, String>(0))?
            .collect::<Result<Vec<_>, _>>()?;
        for identity in &stale {
            // The delete triggers drop the directory row with its sources.
            transaction
                .prepare_cached("DELETE FROM rch_identity_announces WHERE directory_owner=?1")?
                .execute([identity])?;
            transaction
                .prepare_cached("DELETE FROM rch_identity_states WHERE directory_identity=?1")?
                .execute([identity])?;
        }
        transaction.commit()?;
        Ok(stale.len())
    }
}
