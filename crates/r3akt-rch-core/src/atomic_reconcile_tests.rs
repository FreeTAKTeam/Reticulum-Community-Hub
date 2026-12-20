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

#[test]
fn atomic_rights_batch_and_assignment_with_asset() {
    let mut core = RchCore::default();
    let _ = core.handle_command(&command(
        "mission.registry.mission.upsert",
        json!({ "uid": "m-p0", "mission_name": "P0 Mission" }),
    ));
    let _ = core.handle_command(&command(
        "mission.registry.team.upsert",
        json!({ "uid": "t-p0", "team_name": "P0 Team", "mission_uid": "m-p0" }),
    ));
    let _ = core.handle_command(&command(
        "mission.registry.team_member.upsert",
        json!({
            "uid": "tm-p0",
            "team_uid": "t-p0",
            "rns_identity": "cc33",
            "display_name": "Operator P0"
        }),
    ));

    // Invalid grant action inside batch must reject atomically without assigning mission access.
    let invalid_batch = core.handle_command(&command(
        "mission.registry.rights.batch.apply",
        json!({
            "mission_access_changes": [{
                "action": "assign",
                "mission_uid": "m-p0",
                "subject_type": "team_member",
                "subject_id": "tm-p0",
                "role": "MISSION_OWNER"
            }],
            "grant_changes": [{
                "action": "bogus",
                "subject_type": "team_member",
                "subject_id": "tm-p0",
                "operation": "mission.registry.log.read",
                "scope_type": "mission",
                "scope_id": "m-p0"
            }]
        }),
    ));
    assert_eq!(invalid_batch.result.status, CommandResultStatus::Rejected);
    let access_after_invalid = core.handle_command(&command(
        "mission.registry.rights.mission_access.list",
        json!({ "mission_uid": "m-p0" }),
    ));
    assert_eq!(
        access_after_invalid.event.expect("list").payload["mission_access_assignments"],
        json!([])
    );

    // Valid batch applies both mission access and operation right in one command.
    let ok_batch = core.handle_command(&command(
        "mission.registry.rights.batch.apply",
        json!({
            "mission_access_changes": [{
                "action": "assign",
                "mission_uid": "m-p0",
                "subject_type": "team_member",
                "subject_id": "tm-p0",
                "role": "MISSION_OWNER"
            }],
            "grant_changes": [{
                "action": "grant",
                "subject_type": "team_member",
                "subject_id": "tm-p0",
                "operation": "mission.registry.log.write",
                "scope_type": "mission",
                "scope_id": "m-p0"
            }]
        }),
    ));
    assert_eq!(ok_batch.result.status, CommandResultStatus::Accepted);
    let ok_payload = ok_batch.event.expect("batch event").payload;
    assert_eq!(ok_payload["applied_mission_access"].as_array().map(Vec::len), Some(1));
    assert_eq!(ok_payload["applied_grants"].as_array().map(Vec::len), Some(1));

    // Atomic assignment with invalid task must fail WITHOUT creating an orphaned asset.
    let bad_assign = core.handle_command(&command(
        "mission.registry.assignment.assign_with_asset",
        json!({
            "mission_uid": "m-p0",
            "task_uid": "nonexistent-task",
            "team_member_uid": "tm-p0",
            "team_member_rns_identity": "cc33",
            "default_asset_name": "ORPHAN-ASSET"
        }),
    ));
    assert_eq!(bad_assign.result.status, CommandResultStatus::Rejected);
    assert!(core.assets().is_empty(), "must not create orphaned asset");

    // Seed a real checklist task and verify atomic asset provisioning + assignment.
    seed_checklist_with_task(&mut core);

    let assigned = core.handle_command(&command(
        "mission.registry.assignment.assign_with_asset",
        json!({
            "mission_uid": "m-p0",
            "task_uid": "task-1",
            "team_member_uid": "tm-p0",
            "team_member_rns_identity": "cc33",
            "default_asset_name": "ASSET-P0"
        }),
    ));
    assert_eq!(assigned.result.status, CommandResultStatus::Accepted);
    let assigned_payload = assigned.event.expect("assigned").payload;
    let asset_uid = assigned_payload["asset"]["asset_uid"]
        .as_str()
        .expect("provisioned asset uid");
    assert_eq!(assigned_payload["asset"]["name"], "ASSET-P0");
    assert_eq!(assigned_payload["assignment"]["assets"], json!([asset_uid]));
}
