#[test]
fn marker_create_ttl_seconds_sets_the_marker_lifetime() {
    let mut core = RchCore::new();
    let created = core.handle_mission_sync_command(&command(
        "mission.marker.create",
        json!({"name": "Roadblock", "lat": 45.1, "lon": -63.2, "ttl_seconds": 600}),
    ));
    let result = &created[1].results_field().expect("result")["result"];
    let ms = |key: &str| {
        r3akt_map_core::time::unix_ms_from_iso8601(result[key].as_str().expect(key)).expect(key)
    };
    assert_eq!(ms("stale_at") - ms("updated_at"), 600_000);

    let rejected = core.handle_mission_sync_command(&command(
        "mission.marker.create",
        json!({"name": "Bad", "lat": 45.1, "lon": -63.2, "ttl_seconds": -1}),
    ));
    assert!(rejected.iter().all(|event| {
        event
            .event_field()
            .is_none_or(|event| event["event_type"] != "mission.marker.created")
    }));
    assert_eq!(core.markers().len(), 1);
}
