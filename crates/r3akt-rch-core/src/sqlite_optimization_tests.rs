#[test]
fn http_reads_from_scoped_rows_match_the_full_snapshot() {
    let mut store = RchSqliteStore::in_memory().expect("store");
    let base = scoped_fixture().snapshot();
    store.save_snapshot(&base).expect("fixture");
    for (kind, args) in [
        ("checklist.template.list", json!({})),
        ("checklist.template.get", json!({"template_uid":"sqlite-template"})),
        ("mission.registry.asset.get", json!({"asset_uid":"sqlite-asset"})),
        ("mission.registry.asset.list", json!({})),
        ("mission.registry.assignment.list", json!({"mission_uid":"sqlite-mission"})),
        ("mission.registry.eam.get", json!({"callsign":"sqlite"})),
        ("mission.registry.eam.latest", json!({"team_member_uid":"sqlite-member"})),
        ("mission.registry.eam.list", json!({})),
        ("mission.registry.eam.team.summary", json!({"team_uid":"sqlite-team"})),
        ("mission.registry.log_entry.list", json!({"mission_uid":"sqlite-mission"})),
        ("mission.registry.mission_change.list", json!({"mission_uid":"sqlite-mission"})),
        (
            "mission.registry.mission.get",
            json!({"mission_uid":"sqlite-mission","expand":"all"}),
        ),
        ("mission.registry.mission.get", json!({"mission_uid":"missing"})),
        ("mission.registry.mission.list", json!({"expand":"all"})),
        ("mission.registry.mission.list", json!({})),
        ("mission.registry.rights.mission_access.list", json!({})),
        ("mission.registry.rights.subjects.list", json!({})),
        ("mission.registry.skill.list", json!({})),
        ("mission.registry.task_skill_requirement.list", json!({})),
        ("mission.registry.team.get", json!({"team_uid":"sqlite-team"})),
        ("mission.registry.team.list", json!({"mission_uid":"sqlite-mission"})),
        (
            "mission.registry.team_member.get",
            json!({"team_member_uid":"sqlite-member"}),
        ),
        ("mission.registry.team_member.list", json!({"team_uid":"sqlite-team"})),
        ("mission.registry.team_member_skill.list", json!({})),
    ] {
        let request = command(kind, args);
        let mut full = RchCore::from_snapshot(base.clone()).expect("domain");
        let mut scoped = store.load_command_core(&request).expect(kind);
        let mut left = serde_json::to_value(full.handle_command(&request).result).expect("full");
        let mut right =
            serde_json::to_value(scoped.handle_command(&request).result).expect("scoped");
        scrub_dynamic(&mut left);
        scrub_dynamic(&mut right);
        assert_eq!(left, right, "{kind} {}", request.args);
    }
    assert!(store.is_reusable().expect("no read transaction left open"));
}

#[test]
fn read_sets_decode_an_overlapping_row_once_in_linear_time() {
    let mut store = RchSqliteStore::in_memory().expect("store");
    let states = (0..40_000)
        .map(|index| IdentityStateRecord {
            identity: format!("peer{index:05}"),
            is_banned: true,
            is_blackholed: false,
            updated_ts_ms: 1,
        })
        .collect::<Vec<_>>();
    store.upsert_identity_states(&states).expect("states");
    let started = std::time::Instant::now();
    let mut read = sqlite_command_reads::ReadSet::new(&store.connection);
    // The sender's own row is loaded first and is reached again by the moderation query.
    read.source("peer00007").expect("source");
    read.collector(None).expect("collector");
    // Comparing every row with every earlier one took minutes here.
    assert!(
        started.elapsed() < std::time::Duration::from_secs(5),
        "{:?}",
        started.elapsed()
    );
    let identities = read
        .snapshot
        .identity_states
        .iter()
        .map(|record| record.identity.as_str())
        .collect::<std::collections::HashSet<_>>();
    assert_eq!(read.snapshot.identity_states.len(), states.len());
    assert_eq!(identities.len(), states.len());
}

#[test]
fn collector_is_quick_beside_a_large_announced_directory() {
    let store = RchSqliteStore::in_memory().expect("store");
    let payload = encode_msgpack(&IdentityStateRecord {
        identity: "peer".into(),
        is_banned: false,
        is_blackholed: false,
        updated_ts_ms: 1,
    })
    .expect("payload");
    // Triggers would only slow the fixture down; the collector reads the state table alone.
    store
        .connection
        .execute_batch("DROP TRIGGER IF EXISTS rch_identity_states_directory_insert;")
        .expect("fixture triggers");
    store
        .connection
        .execute(
            "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM n WHERE i<150000)
             INSERT INTO rch_identity_states(identity,payload,directory_moderated)
             SELECT 'peer'||i,?1,0 FROM n",
            [payload],
        )
        .expect("directory");
    let started = std::time::Instant::now();
    let mut read = sqlite_command_reads::ReadSet::new(&store.connection);
    read.collector(None).expect("collector");
    assert_eq!(read.rows, 0);
    assert!(started.elapsed() < std::time::Duration::from_secs(1));
}

#[test]
fn projection_migration_backs_up_and_backfills_existing_rows() {
    let directory = std::env::temp_dir().join(format!("rch-projection-{}", Uuid::new_v4()));
    std::fs::create_dir(&directory).expect("directory");
    let path = directory.join("state.db");
    let mut store = RchSqliteStore::open(&path).expect("store");
    store
        .upsert_identity_states(&[IdentityStateRecord {
            identity: "owner".into(),
            is_banned: false,
            is_blackholed: false,
            updated_ts_ms: 1,
        }])
        .expect("state");
    store
        .upsert_identity_announces(&[IdentityAnnounceRecord {
            destination_hash: "feedbeef".into(),
            announced_identity_hash: Some("owner".into()),
            display_name: None,
            source_interface: Some("destination".into()),
            announce_capabilities: vec![],
            client_type: "rem".into(),
            first_seen_ts_ms: 1,
            last_seen_ts_ms: 1,
        }])
        .expect("announce");
    // A version 11 database, holding a dispatch row written before the column existed.
    let triggers = store
        .connection
        .prepare("SELECT name FROM sqlite_master WHERE type='trigger' AND sql LIKE '%rch_identity_directory%'")
        .expect("triggers")
        .query_map([], |row| row.get::<_, String>(0))
        .expect("triggers")
        .collect::<Result<Vec<_>, _>>()
        .expect("triggers");
    for name in triggers {
        store
            .connection
            .execute_batch(&format!("DROP TRIGGER {name};"))
            .expect("drop trigger");
    }
    store
        .connection
        .execute_batch(
            r#"ALTER TABLE rch_broker_dispatch DROP COLUMN destination;
               ALTER TABLE rch_identity_directory DROP COLUMN destinations;
               INSERT INTO rch_broker_dispatch(operation_id,message_id,payload,state,daemon_message_id)
                 VALUES('op','message','{"request":{"destination":"peer-a"}}','pending',NULL);
               DELETE FROM rch_schema_migrations WHERE version=12;
               UPDATE rch_settings SET setting_value='11' WHERE setting_key='schema_version';"#,
        )
        .expect("version 11 fixture");
    drop(store);

    let store = RchSqliteStore::open(&path).expect("migrate");
    let row: (String, String, String) = store
        .connection
        .query_row(
            "SELECT payload,state,destination FROM rch_broker_dispatch WHERE operation_id='op'",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .expect("dispatch row");
    assert_eq!(
        row,
        (
            r#"{"request":{"destination":"peer-a"}}"#.into(),
            "pending".into(),
            "peer-a".into()
        )
    );
    let search = |store: &RchSqliteStore, text: &str, offset| {
        store
            .load_identity_directory_page(
                &IdentityDirectoryQuery {
                    limit: 50,
                    offset,
                    search: Some(text.into()),
                    ..Default::default()
                },
                &[],
            )
            .expect("search")
    };
    assert_eq!(search(&store, "dbee", 0).total, 1);
    // A page past the end still reports how many rows match.
    let past_end = search(&store, "dbee", 10);
    assert_eq!((past_end.entries.len(), past_end.total), (0, 1));
    // The recreated triggers keep the projection current.
    store
        .connection
        .execute("DELETE FROM rch_identity_announces", [])
        .expect("expire announce");
    assert_eq!(search(&store, "dbee", 0).total, 0);
    drop(store);
    let backup = Connection::open(format!("{}.pre-migration-v12.bak", path.display()))
        .expect("backup before the migration");
    assert_eq!(
        backup
            .query_row("SELECT count(*) FROM rch_broker_dispatch", [], |row| row
                .get::<_, i64>(0))
            .expect("backed up rows"),
        1
    );
    drop(backup);
    std::fs::remove_dir_all(directory).expect("cleanup");
}

#[test]
fn system_events_keep_the_newest_window() {
    let mut store = RchSqliteStore::in_memory().expect("store");
    for index in 0..205 {
        store
            .upsert_system_event(&SystemEventRecord {
                event_id: format!("event-{index}"),
                event_type: "test".into(),
                message: String::new(),
                metadata: json!({}),
                timestamp_ms: index,
            })
            .expect("event");
    }
    let range: (i64, String, String) = store
        .connection
        .query_row(
            "SELECT count(*),
                (SELECT event_id FROM rch_system_events ORDER BY id LIMIT 1),
                (SELECT event_id FROM rch_system_events ORDER BY id DESC LIMIT 1)
             FROM rch_system_events",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .expect("window");
    assert_eq!(range, (200, "event-5".into(), "event-204".into()));
}

#[test]
fn durable_writers_keep_the_wal_bounded_and_replace_relaxed_connections() {
    let directory = std::env::temp_dir().join(format!("rch-durable-wal-{}", Uuid::new_v4()));
    std::fs::create_dir(&directory).expect("directory");
    let path = directory.join("state.db");
    drop(RchSqliteStore::open(&path).expect("migrate"));
    let relaxed = RchSqliteStore::open_initialized(&path).expect("writer");
    assert!(relaxed.is_reusable().expect("reusable"));
    let mut durable = RchSqliteStore::open(&path).expect("durable writer");
    durable.enable_durable_inbox().expect("durable custody");
    // It still commits with synchronous=NORMAL, which could lose an acknowledged event.
    assert!(!relaxed.is_reusable().expect("replaced"));
    assert!(durable.is_reusable().expect("reusable"));
    assert!(
        RchSqliteStore::open_read_only(&path)
            .expect("reader")
            .is_reusable()
            .expect("reusable")
    );
    let mut message = scoped_fixture().messages()[0].clone();
    message.content = "x".repeat(256 * 1024);
    let mut largest = 0;
    for index in 0..60 {
        message.message_id = format!("wal-{index}");
        durable.upsert_message(&message).expect("message");
        largest = largest.max(
            std::fs::metadata(format!("{}-wal", path.display()))
                .expect("wal")
                .len(),
        );
    }
    assert!(largest < 8 * 1024 * 1024, "{largest}");
    drop((relaxed, durable));
    std::fs::remove_dir_all(directory).expect("cleanup");
}

/// A write that first reads must wait for another writer; `SQLite` refuses at once when a
/// transaction asks for the write lock after its snapshot became old.
#[test]
fn concurrent_writers_wait_for_each_other() {
    let directory = std::env::temp_dir().join(format!("rch-writers-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir(&directory).expect("directory");
    let path = directory.join("state.db");
    drop(RchSqliteStore::open(&path).expect("migrate"));
    std::thread::scope(|scope| {
        for writer in 0..4 {
            let path = &path;
            scope.spawn(move || {
                let mut store = RchSqliteStore::open_initialized(path).expect("writer");
                for index in 0..150 {
                    let marker = r3akt_map_core::MarkerRecord::create(
                        r3akt_map_core::MarkerDraft {
                            marker_type: "marker".into(),
                            symbol: "marker".into(),
                            name: "Marker".into(),
                            category: "marker".into(),
                            position: r3akt_map_core::Position::new(1.0, 1.0).expect("position"),
                            notes: None,
                            origin_rch: String::new(),
                        },
                        format!("marker-{writer}-{index}"),
                        1,
                    );
                    store.upsert_marker(&marker).expect("waits for its turn");
                }
            });
        }
    });
    let store = RchSqliteStore::open_initialized(&path).expect("writer");
    // A snapshot read on a write connection must not reserve the database.
    let other = Connection::open(&path).expect("other");
    other.execute_batch("BEGIN IMMEDIATE").expect("reserve");
    assert_eq!(
        store.load_r3akt_read_snapshot().expect("read").markers.len(),
        600
    );
    drop((store, other));
    std::fs::remove_dir_all(directory).expect("cleanup");
}
