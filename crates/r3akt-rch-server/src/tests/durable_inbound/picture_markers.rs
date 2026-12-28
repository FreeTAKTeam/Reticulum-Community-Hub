//! A picture marker is for the team that got the picture: its metadata tells
//! where the camera was. Every other marker stays shared across teams.

use super::pictures::{
    DRONE, DRONE_ID, MARKER, MATE, MATE_ID, OTHER_TEAM, OUTSIDER, OUTSIDER_ID, PICTURE, TEAM,
    THUMB, create_args, open_state, result_of, send, sha, state,
};
use super::*;
use axum::Json;
use axum::extract::{Path, State};

const PLAIN: &str = "fedcba9876543210fedcba9876543210";
const UNKNOWN: &str = "00000000000000000000000000000001";

type Peer = (&'static str, &'static str);
const DRONE_PEER: Peer = (DRONE, DRONE_ID);
const MATE_PEER: Peer = (MATE, MATE_ID);
const OUTSIDER_PEER: Peer = (OUTSIDER, OUTSIDER_ID);

fn group(team: Option<&str>) -> Value {
    team.map_or_else(|| json!({}), |team| json!({ "11": team }))
}

/// One picture marker and one ordinary marker, both sent to the drone's team.
fn with_markers() -> crate::AppState {
    let state = state();
    let created = send(
        &state,
        PICTURE,
        DRONE,
        DRONE_ID,
        "mission.marker.create",
        create_args(&sha(THUMB)),
        json!({"11": TEAM, "6": ["jpg", THUMB]}),
    );
    assert_eq!(result_of(&created, DRONE)["10"]["status"], "result");
    let plain = json!({"object_destination_hash": PLAIN, "marker_type": "fire", "symbol": "fire",
        "category": "incident", "name": "Ridge", "lat": 10.0, "lon": 20.0});
    let created = send(
        &state,
        "plain",
        DRONE,
        DRONE_ID,
        "mission.marker.create",
        plain,
        json!({ "11": TEAM }),
    );
    assert_eq!(result_of(&created, DRONE)["10"]["status"], "result");
    state
}

/// The marker IDs in every message that a list produced, by destination.
fn listed(
    state: &crate::AppState,
    id: &str,
    from: Peer,
    team: Option<&str>,
) -> Vec<(String, Vec<String>)> {
    let ids = |markers: &Value| {
        markers
            .as_array()
            .expect("markers")
            .iter()
            .map(|marker| {
                marker["object_destination_hash"]
                    .as_str()
                    .expect("id")
                    .into()
            })
            .collect::<Vec<String>>()
    };
    let sent = send(
        state,
        id,
        from.0,
        from.1,
        "mission.marker.list",
        json!({}),
        group(team),
    );
    sent.iter()
        .filter(|request| request["fields"]["10"]["status"] != "accepted")
        .map(|request| {
            let result = ids(&request["fields"]["10"]["result"]["markers"]);
            assert_eq!(
                result,
                ids(&request["fields"]["13"]["payload"]["markers"]),
                "{id}: the result and its event agree"
            );
            (request["destination"].as_str().expect("to").into(), result)
        })
        .collect()
}

fn answer(sent: Vec<(String, Vec<String>)>, to: &str) -> Vec<String> {
    sent.into_iter()
        .find(|(destination, _)| destination == to)
        .expect("answer")
        .1
}

fn sql(state: &crate::AppState, statement: &str) {
    let changed = rusqlite::Connection::open(state_db(state))
        .expect("db")
        .execute(statement, [])
        .expect("update");
    assert_eq!(changed, 1, "{statement}");
}

fn join(state: &crate::AppState, id: &str, uid: &str, team: &str, identity: &str) {
    let args = json!({"uid": uid, "team_uid": team, "rns_identity": identity, "display_name": uid});
    let joined = send(
        state,
        id,
        DRONE,
        DRONE_ID,
        "mission.registry.team_member.upsert",
        args,
        json!({}),
    );
    assert_ne!(result_of(&joined, DRONE)["10"]["status"], "rejected");
}

#[test]
fn marker_list_keeps_a_picture_inside_its_team() {
    let check = |state: &crate::AppState, step: &str| {
        for (index, team) in [None, Some(OTHER_TEAM)].into_iter().enumerate() {
            let id = format!("{step}-outsider-{index}");
            for (to, markers) in listed(state, &id, OUTSIDER_PEER, team) {
                assert_eq!(markers, [PLAIN], "{id} to {to}");
            }
        }
        for (index, team) in [None, Some(TEAM)].into_iter().enumerate() {
            let id = format!("{step}-mate-{index}");
            let markers = answer(listed(state, &id, MATE_PEER, team), MATE);
            assert_eq!(markers, [MARKER, PLAIN], "{id}");
        }
    };
    let state = with_markers();
    check(&state, "new");

    let db = state_db(&state);
    drop(state);
    let state = open_state(&db);
    check(&state, "restart");
    assert_eq!(state.markers.read().expect("markers").len(), 2);

    // A picture from before the hub kept the team: the writer's teams count.
    sql(&state, "UPDATE rch_marker_pictures SET team_uid=NULL");
    check(&state, "older");
    // Nobody is known to be allowed when the writer is unknown too.
    sql(
        &state,
        &format!("DELETE FROM r3s_marker_writers WHERE origin_id='{MARKER}'"),
    );
    let markers = answer(listed(&state, "no-writer", MATE_PEER, None), MATE);
    assert_eq!(markers, [PLAIN]);
    // Listing never deletes what it leaves out.
    let kept: i64 = rusqlite::Connection::open(&db)
        .expect("db")
        .query_row("SELECT COUNT(*) FROM rch_markers", [], |row| row.get(0))
        .expect("count");
    assert_eq!(kept, 2);
}

/// A list with a TEAM is relayed to that TEAM, so it must not carry another
/// TEAM's picture there, even when the sender may see both.
#[test]
fn someone_in_two_teams_does_not_carry_a_picture_from_one_to_the_other() {
    let state = with_markers();
    join(&state, "join", "member-mate-2", OTHER_TEAM, MATE_ID);

    assert_eq!(
        answer(listed(&state, "both", MATE_PEER, None), MATE),
        [MARKER, PLAIN]
    );
    let relayed = listed(&state, "other", MATE_PEER, Some(OTHER_TEAM));
    assert!(relayed.iter().any(|(to, _)| to == OUTSIDER), "{relayed:?}");
    for (to, markers) in relayed {
        assert_eq!(markers, [PLAIN], "to {to}");
    }

    let renamed = send(
        &state,
        "rename",
        MATE,
        MATE_ID,
        "mission.marker.patch",
        json!({"object_destination_hash": MARKER, "name": "Roof"}),
        json!({ "11": OTHER_TEAM }),
    );
    assert_eq!(result_of(&renamed, MATE)["10"]["status"], "result");
    assert!(
        renamed.iter().all(|r| r["destination"] != OUTSIDER),
        "{renamed:#?}"
    );
    let event = result_of(&renamed, DRONE);
    assert_eq!(event["11"], TEAM);
    assert_eq!(event["13"]["payload"]["name"], "Roof");
}

#[test]
fn another_team_cannot_change_or_read_a_picture_marker_by_its_id() {
    let state = with_markers();
    let attempts = [
        ("mission.marker.patch", json!({"name": "Mine"})),
        (
            "mission.marker.position.patch",
            json!({"lat": 1.0, "lon": 2.0}),
        ),
        ("mission.marker.delete", json!({})),
    ];
    for (command, args) in &attempts {
        let run = |marker: &str| {
            // The hub trims an ID and ignores its case, so this one still matches.
            let mut args = args.clone();
            args["object_destination_hash"] = json!(format!(" {} ", marker.to_ascii_uppercase()));
            let id = format!("{command}-{marker}");
            let sent = send(
                &state,
                &id,
                OUTSIDER,
                OUTSIDER_ID,
                command,
                args,
                json!({ "11": OTHER_TEAM }),
            );
            assert!(sent.iter().all(|r| r["destination"] == OUTSIDER), "{id}");
            assert!(sent.iter().all(|r| r["fields"].get("13").is_none()), "{id}");
            let result = result_of(&sent, OUTSIDER)["10"].clone();
            assert_eq!(result["status"], "rejected", "{id}");
            (result["reason_code"].clone(), result["reason"].clone())
        };
        assert_eq!(run(MARKER), run(UNKNOWN), "{command}");
    }
    let marker = state.markers.read().expect("markers")[MARKER].clone();
    assert_eq!((marker.name.as_str(), marker.lat), ("Picture", 44.5));

    // The writer may still remove it after leaving the team.
    join(&state, "leave", "member-drone", OTHER_TEAM, DRONE_ID);
    let deleted = send(
        &state,
        "delete",
        DRONE,
        DRONE_ID,
        "mission.marker.delete",
        json!({ "object_destination_hash": MARKER }),
        json!({ "11": OTHER_TEAM }),
    );
    assert_eq!(result_of(&deleted, DRONE)["10"]["status"], "result");
    assert!(
        deleted.iter().all(|r| r["destination"] == DRONE),
        "{deleted:#?}"
    );
    assert!(!state.markers.read().expect("markers").contains_key(MARKER));
}

/// The operator's own changes go to the roster, which holds every team.
#[tokio::test]
async fn hub_changes_to_a_picture_marker_reach_only_its_team() {
    let state = with_markers();
    for (index, peer) in [DRONE_PEER, MATE_PEER, OUTSIDER_PEER]
        .into_iter()
        .enumerate()
    {
        listed(&state, &format!("roster-{index}"), peer, None);
    }
    let before = |state: &crate::AppState| pending_broker_requests(&state_db(state)).len();
    let sent_since = |state: &crate::AppState, count: usize| {
        let mut to = pending_broker_requests(&state_db(state))
            .into_iter()
            .skip(count)
            .map(|request| request["destination"].as_str().expect("to").to_string())
            .collect::<Vec<_>>();
        to.sort();
        to
    };
    let rename = |marker: &str| {
        crate::patch_marker(
            Path(marker.to_string()),
            State(state.clone()),
            Json(crate::MarkerUpdatePayload {
                name: "Renamed".into(),
            }),
        )
    };

    // This roster holds each peer under its identity and its destination.
    let everyone = [DRONE_ID, MATE_ID, OUTSIDER_ID, DRONE, MATE, OUTSIDER];
    let team = [DRONE_ID, MATE_ID, DRONE, MATE];

    let count = before(&state);
    assert_eq!(rename(PLAIN).await.expect("rename").0["status"], "ok");
    assert_eq!(sent_since(&state, count), everyone);
    let count = before(&state);
    assert_eq!(rename(MARKER).await.expect("rename").0["status"], "ok");
    assert_eq!(sent_since(&state, count), team);
    let recorded = |id: &str| {
        let records = state.telemetry_records.read().expect("telemetry");
        records.iter().any(|record| record.peer_destination == id)
    };
    assert!(recorded(PLAIN));
    assert!(!recorded(MARKER), "telemetry also goes to TAK");

    let delete = |marker: &str| crate::delete_marker(Path(marker.into()), State(state.clone()));
    let count = before(&state);
    assert_eq!(delete(PLAIN).await.expect("delete").0["status"], "ok");
    // Deletes go to REM only, which this fixture knows by identity.
    assert_eq!(sent_since(&state, count), [DRONE_ID, MATE_ID, OUTSIDER_ID]);
    let count = before(&state);
    assert_eq!(delete(MARKER).await.expect("delete").0["status"], "ok");
    assert_eq!(sent_since(&state, count), [DRONE_ID, MATE_ID]);
}

/// The drone reports its position for its picture marker and an ordinary one.
fn report_positions(state: &crate::AppState) {
    use r3akt_map_core::sensor::{AltitudeDatum, OriginPosition};
    use r3akt_map_core::sensor_wire::{OriginFixEvent, SensorEvent, encode_origin_sensor_stream};

    let now = u64::try_from(crate::unix_now_ms()).expect("time");
    let mut store = RchSqliteStore::open(state_db(state)).expect("store");
    let mut unit = store.begin_r3akt_command().expect("unit");
    for (peer, right) in [
        (DRONE, "mission.content.write"),
        (DRONE, "mission.content.read"),
        (MATE, "mission.content.read"),
        (OUTSIDER, "mission.content.read"),
    ] {
        unit.core_mut().grant_identity_capability(peer, right);
    }
    unit.commit().expect("rights");
    let mut unit = store.begin_r3akt_command().expect("unit");
    for id in [MARKER, PLAIN] {
        let position = OriginPosition {
            lat: 45.0,
            lon: -63.0,
            alt_m: None,
            altitude_datum: AltitudeDatum::Unknown,
            fix_at_ms: now,
            speed_mps: None,
            course_deg: None,
            accuracy_m: None,
        };
        let stream = encode_origin_sensor_stream(id, Some(&position), &[]).expect("stream");
        let fix = SensorEvent::OriginFix(OriginFixEvent {
            origin_id: id.into(),
            position,
        });
        let fields = json!({
            "3": r3akt_map_core::msgpack::to_json(&stream).expect("stream"),
            "13": [fix],
        });
        let changed = unit.stage_sensor_frame(DRONE, &fields, now).expect("frame");
        assert_eq!(changed, [id]);
    }
    unit.commit().expect("commit");
}

/// A drone can report sensor readings for its own picture marker. The
/// telemetry collector sends such an object with its marker, picture included.
#[test]
fn telemetry_collector_keeps_a_picture_marker_inside_its_team() {
    let state = with_markers();
    report_positions(&state);

    let collected = |id: &str, source: &str| {
        let before = pending_broker_requests(&state_db(&state)).len();
        let fields = json!({ crate::FIELD_COMMANDS.to_string(): [{"1": 0}] });
        apply_daemon_messages(
            &state,
            json!([{"id": id, "source": source, "destination": "local-destination", "fields": fields}]),
        );
        let mut origins = pending_broker_requests(&state_db(&state))
            .into_iter()
            .skip(before)
            .filter_map(|request| request["fields"]["13"].as_array().cloned())
            .flatten()
            .filter(|event| event["event_type"] == "mission.marker.created")
            .map(|event| {
                let id = event["payload"]["object_destination_hash"].as_str();
                id.expect("id").to_string()
            })
            .collect::<Vec<_>>();
        origins.sort();
        origins
    };
    assert_eq!(collected("collect-mate", MATE), [MARKER, PLAIN]);
    assert_eq!(collected("collect-outsider", OUTSIDER), [PLAIN]);
}

/// The TAK connector polls this list and leaves out what is only for a team.
#[tokio::test]
async fn sensor_list_marks_a_picture_marker_as_only_for_its_team() {
    let state = with_markers();
    report_positions(&state);
    let list = crate::sensor_api::list(State(state)).await.expect("list").0;
    let marked = list["items"]
        .as_array()
        .expect("items")
        .iter()
        .map(|item| (item["originId"].clone(), item["teamOnly"].clone()))
        .collect::<Vec<_>>();
    assert_eq!(
        marked,
        [(json!(MARKER), json!(true)), (json!(PLAIN), json!(false))]
    );
}

/// Before #427 a hub change to a picture marker recorded telemetry, which the
/// TAK connector polls and sends on.
#[tokio::test]
async fn restart_removes_telemetry_recorded_earlier_for_picture_markers() {
    const DELETED: &str = "0123456789abcdef0123456789abcde0";
    const USER: &str = "0123456789abcdef0123456789abcde1";
    let state = with_markers();
    let record_as_before = |marker: &r3akt_map_core::MarkerRecord, event: &str| {
        state
            .record_telemetry(
                &marker.object_destination_hash,
                crate::marker_telemetry_payload(event, marker),
                marker.updated_ts_ms / 1000,
                Some(marker.name.clone()),
            )
            .expect("record");
    };
    let markers = state.markers.read().expect("markers").clone();
    record_as_before(&markers[MARKER], "marker.updated");
    record_as_before(&markers[PLAIN], "marker.updated");
    // This one is deleted, and the hub kept nothing else about it.
    let mut deleted = markers[MARKER].clone();
    deleted.object_destination_hash = DELETED.into();
    record_as_before(&deleted, "marker.deleted");
    let position = json!({"location": {"latitude": 1.0, "longitude": 2.0}});
    state
        .record_telemetry(USER, position, 1, None)
        .expect("record");

    let polled = |state: &crate::AppState| {
        let mut ids = crate::telemetry_entries_for_query(state, 0, None)
            .expect("telemetry")
            .iter()
            .map(|entry| entry["peer_destination"].as_str().expect("id").to_string())
            .collect::<Vec<_>>();
        ids.sort();
        ids
    };
    assert_eq!(polled(&state), [DELETED, USER, MARKER, PLAIN]);
    let db = state_db(&state);
    drop(state);
    assert_eq!(polled(&open_state(&db)), [USER, PLAIN]);
    let stored: i64 = rusqlite::Connection::open(&db)
        .expect("db")
        .query_row("SELECT COUNT(*) FROM rch_telemetry_records", [], |row| {
            row.get(0)
        })
        .expect("count");
    assert_eq!(stored, 2);
}
