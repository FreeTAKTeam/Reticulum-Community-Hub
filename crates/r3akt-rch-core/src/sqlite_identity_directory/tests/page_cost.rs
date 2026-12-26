use super::*;

/// Measured on a hub with 217,000 identities: 51 connected clients made every page scan the
/// client list per identity, and the final join scan every state.
#[test]
fn page_cost_does_not_grow_with_connected_clients() {
    let mut store = RchSqliteStore::in_memory().unwrap();
    let ids = (0..2000).map(|n| format!("id{n:05}")).collect::<Vec<_>>();
    let states = ids.iter().map(|id| state(id, false)).collect::<Vec<_>>();
    let announces = ids
        .iter()
        .map(|id| announce(&format!("d-{id}"), id, "Peer", "destination", "rem", 1))
        .collect::<Vec<_>>();
    store.upsert_identity_states(&states).unwrap();
    store.upsert_identity_announces(&announces).unwrap();
    let sql = page_sql(true, false);
    let steps = |clients: usize| {
        let overlays = ids[..clients]
            .iter()
            .map(|id| serde_json::json!({"identity": id, "display_name": "Client", "voice_destination": null}))
            .collect::<Vec<_>>();
        let overlays = serde_json::to_string(&overlays).unwrap();
        let mut statement = store.connection.prepare(&sql).unwrap();
        let bindings = params![overlays, None::<String>, None::<String>, 5, "id0", 50, 0];
        let rows = statement.query_map(bindings, |_| Ok(())).unwrap().count();
        assert_eq!(rows, 50);
        assert_eq!(
            statement.get_status(rusqlite::StatementStatus::AutoIndex),
            0
        );
        statement.get_status(rusqlite::StatementStatus::VmStep)
    };
    let (alone, busy) = (steps(0), steps(100));
    assert!(busy < alone * 5 / 4, "{alone} steps became {busy}");
}
