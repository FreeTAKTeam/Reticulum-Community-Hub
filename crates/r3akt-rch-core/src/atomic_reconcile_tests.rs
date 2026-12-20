#[test]
fn atomic_replace_mission_zones_and_team_member_clients() {
    let mut core = RchCore::default();

    // Seed mission and two zones.
    let z1 = core.handle_command(&command(
        "mission.zone.create",
        json!({
            "name": "Zone A",
            "points": [
                {"lat": 45.0, "lon": -75.0},
                {"lat": 45.1, "lon": -75.0},
                {"lat": 45.1, "lon": -74.9}
            ]
        }),
    ));
    let zone_a = z1.event.expect("zone a").payload["zone_id"]
        .as_str()
        .expect("zone_a id")
        .to_string();
    let z2 = core.handle_command(&command(
        "mission.zone.create",
        json!({
            "name": "Zone B",
            "points": [
                {"lat": 46.0, "lon": -76.0},
                {"lat": 46.1, "lon": -76.0},
                {"lat": 46.1, "lon": -75.9}
            ]
        }),
    ));
    let zone_b = z2.event.expect("zone b").payload["zone_id"]
        .as_str()
        .expect("zone_b id")
        .to_string();

    let _ = core.handle_command(&command(
        "mission.registry.mission.upsert",
        json!({ "uid": "m-atomic", "mission_name": "Atomic Mission" }),
    ));
    let _ = core.handle_command(&command(
        "mission.registry.mission.zone.link",
        json!({ "mission_uid": "m-atomic", "zone_id": zone_a }),
    ));

    // Invalid zone in desired list must fail atomically without unlinking zone_a.
    let invalid = core.handle_command(&command(
        "mission.registry.mission.zones.replace",
        json!({ "mission_uid": "m-atomic", "zone_ids": [zone_b, "nonexistent-zone"] }),
    ));
    assert_eq!(invalid.result.status, CommandResultStatus::Rejected);
    let after_invalid = core.handle_command(&command(
        "mission.registry.mission.get",
        json!({ "mission_uid": "m-atomic" }),
    ));
    assert_eq!(
        after_invalid.event.expect("get").payload["zones"],
        json!([zone_a])
    );

    // Valid replace swaps zone_a -> zone_b and deduplicates.
    let replaced = core.handle_command(&command(
        "mission.registry.mission.zones.replace",
        json!({ "mission_uid": "m-atomic", "zone_ids": [zone_b, zone_b] }),
    ));
    assert_eq!(replaced.result.status, CommandResultStatus::Accepted);
    assert_eq!(
        replaced.event.expect("replaced").payload["zones"],
        json!([zone_b])
    );

    // Seed team + team member and test atomic client identity replacement.
    let _ = core.handle_command(&command(
        "mission.registry.team.upsert",
        json!({ "uid": "team-atomic", "team_name": "Alpha", "mission_uid": "m-atomic" }),
    ));
    let _ = core.handle_command(&command(
        "mission.registry.team_member.upsert",
        json!({
            "uid": "member-atomic",
            "team_uid": "team-atomic",
            "rns_identity": "aa11",
            "display_name": "Operator One"
        }),
    ));
    let _ = core.handle_command(&command(
        "mission.registry.team_member.client.link",
        json!({ "team_member_uid": "member-atomic", "client_identity": "client-old" }),
    ));

    // Missing client_identities key is rejected without clearing existing links.
    let missing = core.handle_command(&command(
        "mission.registry.team_member.clients.replace",
        json!({ "team_member_uid": "member-atomic" }),
    ));
    assert_eq!(missing.result.status, CommandResultStatus::Rejected);

    // Valid replace normalizes case, deduplicates, and removes client-old.
    let replaced_clients = core.handle_command(&command(
        "mission.registry.team_member.clients.replace",
        json!({
            "team_member_uid": "member-atomic",
            "client_identities": ["CLIENT-NEW-B", " client-new-a ", "client-new-b"]
        }),
    ));
    assert_eq!(
        replaced_clients.result.status,
        CommandResultStatus::Accepted
    );
    assert_eq!(
        replaced_clients.event.expect("replaced clients").payload["client_identities"],
        json!(["client-new-a", "client-new-b"])
    );
}
