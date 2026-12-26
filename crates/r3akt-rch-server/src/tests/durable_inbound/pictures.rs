//! Picture markers (r3akt-uas #19): thumbnail relay with the marker, reduced
//! image upload kept on RCH, retrieval answered to the requester only.

use super::*;

pub(super) const TEAM: &str = "d6b6e188b910d6bdd24d04b7a7ec5444";
pub(super) const OTHER_TEAM: &str = "43341e5c822d99857fa6e8641f2ca9c0";
pub(super) const DRONE_ID: &str = "11111111111111111111111111111111";
pub(super) const DRONE: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
pub(super) const MATE_ID: &str = "22222222222222222222222222222222";
pub(super) const MATE: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
pub(super) const OUTSIDER_ID: &str = "33333333333333333333333333333333";
pub(super) const OUTSIDER: &str = "cccccccccccccccccccccccccccccccc";
pub(super) const MARKER: &str = "0123456789abcdef0123456789abcdef";
pub(super) const PICTURE: &str = "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff";
pub(super) const THUMB: &[u8] = &[0xff, 0xd8, 0xff, 0xe0, 1, 2, 3];
const REDUCED: &[u8] = &[0xff, 0xd8, 0xff, 0xe0, 9, 8, 7, 6, 5];

pub(super) fn sha(bytes: &[u8]) -> String {
    r3akt_map_core::marker_picture::sha256_hex(bytes)
}

pub(super) fn state() -> crate::AppState {
    let setup = |command_type: &str, args: Value| r3akt_profile_rch::MissionCommandEnvelope {
        command_id: format!("setup-{command_type}-{args}"),
        source: r3akt_profile_rch::RchSource::new("setup-source"),
        timestamp: "2026-11-17T12:00:00Z".to_string(),
        command_type: command_type.to_string(),
        args,
        correlation_id: None,
        topics: Vec::new(),
    };
    let mut core = RchCore::new();
    for (uid, name) in [(TEAM, "Yellow"), (OTHER_TEAM, "Blue")] {
        core.handle_command(&setup(
            "mission.registry.team.upsert",
            json!({ "uid": uid, "team_name": name }),
        ));
    }
    for (uid, team, identity) in [
        ("member-drone", TEAM, DRONE_ID),
        ("member-mate", TEAM, MATE_ID),
        ("member-outsider", OTHER_TEAM, OUTSIDER_ID),
    ] {
        core.handle_command(&setup(
            "mission.registry.team_member.upsert",
            json!({"uid": uid, "team_uid": team, "rns_identity": identity, "display_name": uid}),
        ));
    }
    for (identity, destination) in [(DRONE_ID, DRONE), (MATE_ID, MATE), (OUTSIDER_ID, OUTSIDER)] {
        core.record_identity_announce(
            destination,
            Some(identity.to_string()),
            Some(identity.to_string()),
            Some("destination".to_string()),
            vec!["r3akt".to_string(), "EmergencyMessages".to_string()],
        )
        .expect("announce");
    }
    let db = std::env::temp_dir().join(format!("r3akt-picture-marker-{}.db", Uuid::new_v4()));
    RchSqliteStore::open(&db)
        .expect("store")
        .save_snapshot(&core.snapshot())
        .expect("snapshot");
    open_state(&db)
}

pub(super) fn open_state(db: &std::path::Path) -> crate::AppState {
    let mut state = crate::AppState::from_sqlite_path(db)
        .expect("state")
        .with_test_reticulumd_source("local-destination");
    state.enable_durable_consumer().expect("durable consumer");
    state
}

/// Sends one command message and returns the broker requests it produced.
pub(super) fn send(
    state: &crate::AppState,
    id: &str,
    source: &str,
    identity: &str,
    command_type: &str,
    args: Value,
    extra: Value,
) -> Vec<Value> {
    let before = pending_broker_requests(&state_db(state)).len();
    let mut fields = json!({ crate::FIELD_COMMANDS.to_string(): [{
        "command_id": format!("cmd-{id}"),
        "command_type": command_type,
        "source": { "rns_identity": identity },
        "timestamp": "2026-11-17T12:00:00Z",
        "args": args
    }] });
    for (key, value) in extra.as_object().expect("extra fields") {
        fields[key] = value.clone();
    }
    apply_daemon_messages(
        state,
        json!([{"id": id, "source": source, "destination": "local-destination", "fields": fields}]),
    );
    pending_broker_requests(&state_db(state))
        .into_iter()
        .skip(before)
        .collect()
}

pub(super) fn result_of(requests: &[Value], destination: &str) -> Value {
    requests
        .iter()
        .filter(|r| r["destination"] == destination)
        .map(|r| r["fields"].clone())
        .find(|f| f["10"]["status"] != "accepted")
        .unwrap_or_else(|| panic!("no result for {destination}: {requests:#?}"))
}

pub(super) fn create_args(thumbnail_sha: &str) -> Value {
    json!({
        "object_destination_hash": MARKER,
        "marker_type": "picture", "symbol": "picture", "category": "picture",
        "name": "Picture", "lat": 44.5, "lon": -1.25,
        "picture": {
            "thumbnail": {"media_type": "image/jpeg", "width": 160, "height": 120, "sha256": thumbnail_sha},
            "captured_at": "2026-11-17T12:00:00Z",
            "camera": {"lat": 44.5001, "lon": -1.2501, "altitude_m": 50.0, "altitude_reference": "takeoff"},
            "crop": "centre"
        }
    })
}

fn upload_args(sha256: &str) -> Value {
    json!({"object_destination_hash": MARKER, "message_id": PICTURE, "media_type": "image/jpeg",
           "width": 1600, "height": 1200, "sha256": sha256})
}

fn get(state: &crate::AppState, id: &str, source: &str, identity: &str, message_id: &str) -> Value {
    let requests = send(
        state,
        id,
        source,
        identity,
        "mission.marker.picture.get",
        json!({ "message_id": message_id }),
        json!({ "11": TEAM }),
    );
    assert!(
        requests.iter().all(|r| r["destination"] == source),
        "{requests:#?}"
    );
    result_of(&requests, source)
}

#[test]
fn picture_marker_thumbnail_relays_and_reduced_image_is_fetched_on_demand() {
    let state = state();
    let thumb = json!(["jpg", THUMB]);

    let created = send(
        &state,
        PICTURE,
        DRONE,
        DRONE_ID,
        "mission.marker.create",
        create_args(&sha(THUMB)),
        json!({"11": TEAM, "6": thumb}),
    );
    let relay = created
        .iter()
        .find(|r| r["destination"] == MATE)
        .unwrap_or_else(|| panic!("team relay: {created:#?}"));
    assert_eq!(relay["fields"]["6"], thumb);
    let payload = &relay["fields"]["13"]["payload"];
    assert_eq!(payload["type"], "picture");
    assert_eq!(payload["picture"]["message_id"], PICTURE);
    assert_eq!(payload["picture"]["crop"], "centre");
    assert!(payload["picture"]["camera"].get("heading_deg").is_none());
    let received = r3akt_map_core::marker_picture::decode_relay(&relay["fields"], "rem".into())
        .expect("decode");
    assert_eq!(received.expect("picture").thumbnail.as_deref(), Some(THUMB));
    assert!(
        created
            .iter()
            .filter(|r| r["destination"] == DRONE)
            .all(|r| r["fields"].get("6").is_none())
    );
    assert!(created.iter().all(|r| r["destination"] != OUTSIDER));

    assert_eq!(
        get(&state, "get-1", MATE, MATE_ID, PICTURE)["10"]["result"]["status"],
        "pending"
    );

    // Only the marker's writer may upload, and only bytes matching the hash.
    let upload = |id: &str, source: &str, identity: &str, args: Value| {
        send(
            &state,
            id,
            source,
            identity,
            "mission.marker.picture.upload",
            args,
            json!({"6": ["jpg", REDUCED]}),
        )
    };
    let denied = upload("up-1", MATE, MATE_ID, upload_args(&sha(REDUCED)));
    assert_eq!(
        result_of(&denied, MATE)["10"]["reason_code"],
        "unauthorized"
    );
    let mismatch = upload("up-2", DRONE, DRONE_ID, upload_args(&sha(THUMB)));
    assert_eq!(result_of(&mismatch, DRONE)["10"]["status"], "rejected");
    let mut unknown = upload_args(&sha(REDUCED));
    unknown["message_id"] = json!("ff".repeat(32));
    let unknown = upload("up-3", DRONE, DRONE_ID, unknown);
    assert_eq!(
        result_of(&unknown, DRONE)["10"]["reason_code"],
        "unknown_picture"
    );

    let stored = upload("up-4", DRONE, DRONE_ID, upload_args(&sha(REDUCED)));
    assert!(
        stored.iter().all(|r| r["destination"] == DRONE),
        "never relayed: {stored:#?}"
    );
    assert_eq!(
        result_of(&stored, DRONE)["10"]["result"]["status"],
        "stored"
    );

    let fetched = get(&state, "get-2", MATE, MATE_ID, PICTURE);
    assert_eq!(fetched["10"]["result"]["status"], "ok");
    assert_eq!(fetched["10"]["result"]["sha256"], sha(REDUCED));
    assert_eq!(fetched["6"], json!(["jpg", REDUCED]));

    let outsider = get(&state, "get-3", OUTSIDER, OUTSIDER_ID, PICTURE);
    assert_eq!(outsider["10"]["result"]["status"], "unauthorized");
    assert!(outsider.get("6").is_none());
    let missing = get(&state, "get-4", MATE, MATE_ID, &"ee".repeat(32));
    assert_eq!(missing["10"]["result"]["status"], "unavailable");
}

/// REM sends two IDs: its command ID and the picture ID. It drops an answer
/// that does not name the picture (#346).
#[test]
fn every_picture_answer_names_its_request_and_its_picture() {
    let state = state();
    let ask = |id: &str, source: &str, identity: &str, team: Option<&str>| {
        let mut fields = json!({ crate::FIELD_COMMANDS.to_string(): [{
            "command_id": format!("marker-picture-get-{id}"),
            "command_type": "mission.marker.picture.get",
            "source": { "rns_identity": identity },
            "timestamp": "2026-11-17T12:00:00Z",
            "correlation_id": PICTURE,
            "args": { "message_id": PICTURE }
        }] });
        if let Some(team) = team {
            fields["11"] = json!(team);
        }
        let before = pending_broker_requests(&state_db(&state)).len();
        apply_daemon_messages(
            &state,
            json!([{"id": id, "source": source, "destination": "local-destination", "fields": fields}]),
        );
        let sent: Vec<Value> = pending_broker_requests(&state_db(&state))
            .into_iter()
            .skip(before)
            .collect();
        let answer = result_of(&sent, source)["10"].clone();
        assert_eq!(answer["command_id"], format!("marker-picture-get-{id}"));
        assert_eq!(answer["correlation_id"], PICTURE);
        answer["result"]["status"].clone()
    };

    assert_eq!(ask("unknown", MATE, MATE_ID, Some(TEAM)), "unavailable");
    send(
        &state,
        PICTURE,
        DRONE,
        DRONE_ID,
        "mission.marker.create",
        create_args(&sha(THUMB)),
        json!({"11": TEAM, "6": ["jpg", THUMB]}),
    );
    assert_eq!(ask("first", MATE, MATE_ID, Some(TEAM)), "pending");
    send(
        &state,
        "up",
        DRONE,
        DRONE_ID,
        "mission.marker.picture.upload",
        upload_args(&sha(REDUCED)),
        json!({"6": ["jpg", REDUCED]}),
    );
    assert_eq!(ask("second", MATE, MATE_ID, None), "ok");
    assert_eq!(
        ask("refused", OUTSIDER, OUTSIDER_ID, Some(TEAM)),
        "unauthorized"
    );
}

#[test]
fn picture_marker_with_mismatched_thumbnail_is_rejected() {
    let state = state();
    let created = send(
        &state,
        PICTURE,
        DRONE,
        DRONE_ID,
        "mission.marker.create",
        create_args(&sha(REDUCED)),
        json!({"11": TEAM, "6": ["jpg", THUMB]}),
    );
    assert!(created.iter().all(|r| r["destination"] == DRONE));
    assert_eq!(result_of(&created, DRONE)["10"]["status"], "rejected");
}

/// #345: the larger picture and its files are for the team that got the marker.
#[test]
fn only_the_team_of_a_picture_can_read_it() {
    fn ask(state: &crate::AppState, id: &str, from: (&str, &str), team: Option<&str>) -> Value {
        let extra = team.map_or_else(|| json!({}), |team| json!({ "11": team }));
        let args = json!({ "message_id": PICTURE });
        let command = "mission.marker.picture.get";
        result_of(
            &send(state, id, from.0, from.1, command, args, extra),
            from.0,
        )
    }
    fn library(state: &crate::AppState, id: &str, from: (&str, &str)) -> Vec<Value> {
        let command = "mission.library.list";
        let sent = send(state, id, from.0, from.1, command, json!({}), json!({}));
        let items = &result_of(&sent, from.0)["10"]["result"]["items"];
        items.as_array().expect("items").clone()
    }
    let refuse_outsider = |state: &crate::AppState, step: &str| {
        for (index, team) in [None, Some(OTHER_TEAM), Some(TEAM)].into_iter().enumerate() {
            let id = format!("{step}-outsider-{index}");
            let refused = ask(state, &id, (OUTSIDER, OUTSIDER_ID), team);
            assert_eq!(
                refused["10"]["result"],
                json!({"status": "unauthorized"}),
                "{id}"
            );
            assert!(refused.get("6").is_none(), "{id}");
        }
        let listed = library(
            state,
            &format!("{step}-outsider-list"),
            (OUTSIDER, OUTSIDER_ID),
        );
        assert!(listed.is_empty(), "{step}: {listed:#?}");
    };
    let serve_mate = |state: &crate::AppState, step: &str| {
        for (index, team) in [None, Some(TEAM)].into_iter().enumerate() {
            let id = format!("{step}-mate-{index}");
            let answer = ask(state, &id, (MATE, MATE_ID), team);
            assert_eq!(answer["10"]["result"]["status"], "ok", "{id}");
            assert_eq!(answer["6"], json!(["jpg", REDUCED]), "{id}");
        }
        let listed = library(state, &format!("{step}-mate-list"), (MATE, MATE_ID));
        assert_eq!(listed.len(), 2, "{step}: {listed:#?}");
        listed
    };

    let state = state();
    send(
        &state,
        PICTURE,
        DRONE,
        DRONE_ID,
        "mission.marker.create",
        create_args(&sha(THUMB)),
        json!({"11": TEAM, "6": ["jpg", THUMB]}),
    );
    refuse_outsider(&state, "pending");
    send(
        &state,
        "up",
        DRONE,
        DRONE_ID,
        "mission.marker.picture.upload",
        upload_args(&sha(REDUCED)),
        json!({"6": ["jpg", REDUCED]}),
    );
    refuse_outsider(&state, "stored");
    let listed = serve_mate(&state, "stored");
    for command in ["mission.library.item.get", "mission.library.item.fetch"] {
        let args = json!({"item_id": listed[0]["item_id"], "rpp_identity": OUTSIDER_ID});
        let id = format!("outsider-{command}");
        let sent = send(&state, &id, OUTSIDER, OUTSIDER_ID, command, args, json!({}));
        let refused = result_of(&sent, OUTSIDER)["10"]["reason_code"].clone();
        assert_eq!(refused, "not_found", "{command}");
    }

    let db = state_db(&state);
    drop(state);
    let state = open_state(&db);
    refuse_outsider(&state, "restart");
    serve_mate(&state, "restart");

    // A picture from before the hub kept the team: the writer's teams count.
    let run = |sql: &str| {
        rusqlite::Connection::open(&db)
            .expect("db")
            .execute(sql, [])
            .expect("update")
    };
    assert_eq!(run("UPDATE rch_marker_pictures SET team_uid=NULL"), 1);
    refuse_outsider(&state, "older");
    serve_mate(&state, "older");
    run("UPDATE rch_marker_pictures SET team_uid='d6b6e188b910d6bdd24d04b7a7ec5444'");

    // Someone who left the team no longer gets it.
    let moved = send(
        &state,
        "move",
        DRONE,
        DRONE_ID,
        "mission.registry.team_member.upsert",
        json!({"uid": "member-mate", "team_uid": OTHER_TEAM, "rns_identity": MATE_ID, "display_name": "member-mate"}),
        json!({}),
    );
    assert_ne!(result_of(&moved, DRONE)["10"]["status"], "rejected");
    let left = ask(&state, "left", (MATE, MATE_ID), None);
    assert_eq!(left["10"]["result"], json!({"status": "unauthorized"}));
    assert!(left.get("6").is_none());
}

/// A full-size image must reach the daemon as one binary value: as a JSON
/// byte array it exceeds the 65,536-node `ZeroMQ` decode budget and the daemon
/// rejects the dispatch, holding every later outbound message.
#[test]
fn large_picture_answer_carries_field_6_as_binary() {
    let state = state();
    let large: Vec<u8> = (0..100_000_u32).map(|i| (i % 251) as u8).collect();
    send(
        &state,
        PICTURE,
        DRONE,
        DRONE_ID,
        "mission.marker.create",
        create_args(&sha(THUMB)),
        json!({"11": TEAM, "6": ["jpg", THUMB]}),
    );
    send(
        &state,
        "up-large",
        DRONE,
        DRONE_ID,
        "mission.marker.picture.upload",
        upload_args(&sha(&large)),
        json!({"6": ["jpg", large]}),
    );
    let fetched = get(&state, "get-large", MATE, MATE_ID, PICTURE);
    assert_eq!(fetched["10"]["result"]["status"], "ok");
    assert_eq!(fetched["6"], json!(["jpg", large]));

    let connection = rusqlite::Connection::open(state_db(&state)).expect("db");
    let payload: String = connection
        .query_row(
            "SELECT payload FROM rch_broker_dispatch WHERE state='pending' ORDER BY rowid DESC LIMIT 1",
            [],
            |row| row.get(0),
        )
        .expect("answer intent");
    let intent: Value = serde_json::from_str(&payload).expect("intent");
    let fields = &intent["request"]["fields"];
    let packed = BASE64_STANDARD
        .decode(
            fields["_lxmf_fields_msgpack_b64"]
                .as_str()
                .expect("packed fields"),
        )
        .expect("base64");
    assert_eq!(
        fields.as_object().map(serde_json::Map::len),
        Some(1),
        "{fields}"
    );
    assert!(
        packed.len() < large.len() + 1_000,
        "field 6 is binary, not one element per byte: {} bytes",
        packed.len()
    );
}
