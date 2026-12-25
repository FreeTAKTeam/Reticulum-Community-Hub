//! Drives the worker and the routes against a stand-in for the `MediaMTX`
//! control API that asks RCH for access, as the real server does.
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};

use axum::body::Body;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, Method, Request, StatusCode};
use axum::response::{IntoResponse as _, Response};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use http_body_util::BodyExt as _;
use serde_json::{Value, json};
use tower::ServiceExt as _;

use r3akt_video::{VideoAnnouncement, decode_video_announcement};

use super::settings::VideoSettings;
use super::worker::run_pass;
use super::*;

mod control;
mod phone;
mod phone_sends;

const TEAM: &str = r3akt_profile_rch::teams::CANONICAL_TEAMS[0].0;
const KEY: &str = "test-api-key";
const PHONE: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const OFFLINE_PHONE: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
const PAUSED_PHONE: &str = "cccccccccccccccccccccccccccccccc";
const OFFER: &str = "v=0 offer\r\n";
const OTHER_APP: &str = "dddddddddddddddddddddddddddddddd";
const OTHER_TEAM_PHONE: &str = "eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee";

#[derive(Default)]
struct Media {
    configured: BTreeMap<String, Value>,
    live: BTreeSet<String>,
    /// More about each live path than its name.
    facts: Value,
    /// The answer of the server's own settings.
    config: Value,
    authorization: Option<String>,
    broken: bool,
    sessions: BTreeSet<String>,
}

type Shared = Arc<Mutex<Media>>;

/// One item per page, so that every list exercises paging.
fn page(items: &[Value], query: &BTreeMap<String, String>) -> Json<Value> {
    let page: usize = query["page"].parse().expect("page");
    Json(json!({
        "itemCount": items.len(),
        "pageCount": items.len(),
        "items": items.get(page).into_iter().collect::<Vec<_>>(),
    }))
}

async fn configured(
    State(media): State<Shared>,
    headers: HeaderMap,
    Query(query): Query<BTreeMap<String, String>>,
) -> Result<Json<Value>, StatusCode> {
    let mut media = media.lock().expect("media");
    if media.broken {
        return Err(StatusCode::INTERNAL_SERVER_ERROR);
    }
    media.authorization = headers
        .get("Authorization")
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
    let items: Vec<Value> = media
        .configured
        .keys()
        .map(|name| json!({"name": name}))
        .collect();
    Ok(page(&items, &query))
}

async fn active(
    State(media): State<Shared>,
    Query(query): Query<BTreeMap<String, String>>,
) -> Json<Value> {
    let media = media.lock().expect("media");
    let items: Vec<Value> = media
        .configured
        .keys()
        .map(|name| {
            let live = media.live.contains(name);
            let mut item = json!({"name": name, "available": live, "tracks": []});
            if let (true, Some(facts)) = (live, media.facts.as_object()) {
                item.as_object_mut().expect("item").extend(facts.clone());
            }
            item
        })
        .collect();
    page(&items, &query)
}

async fn add(
    State(media): State<Shared>,
    Path(name): Path<String>,
    Json(body): Json<Value>,
) -> StatusCode {
    let mut media = media.lock().expect("media");
    if media.configured.insert(name, body).is_some() {
        return StatusCode::BAD_REQUEST;
    }
    StatusCode::OK
}

async fn drop_path(State(media): State<Shared>, Path(name): Path<String>) -> StatusCode {
    let mut media = media.lock().expect("media");
    media.live.remove(&name);
    match media.configured.remove(&name) {
        Some(_) => StatusCode::OK,
        None => StatusCode::NOT_FOUND,
    }
}

async fn server_config(State(media): State<Shared>) -> Json<Value> {
    Json(media.lock().expect("media").config.clone())
}

/// The WebRTC side: one session for each offer to a live path.
async fn whep(
    State(media): State<Shared>,
    Path(name): Path<String>,
    headers: HeaderMap,
    offer: String,
) -> Response {
    let refuse = |status: StatusCode, error: &str| {
        (status, Json(json!({"status": "error", "error": error}))).into_response()
    };
    let mut media = media.lock().expect("media");
    media.authorization = headers
        .get("Authorization")
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
    if media.broken {
        return refuse(StatusCode::INTERNAL_SERVER_ERROR, "broken");
    }
    if !media.live.contains(&name) {
        return refuse(StatusCode::NOT_FOUND, "no stream is available");
    }
    if offer != OFFER {
        return refuse(StatusCode::BAD_REQUEST, "codecs not supported by client");
    }
    let session = uuid::Uuid::new_v4().to_string();
    let location = format!("/{name}/whep/{session}");
    media.sessions.insert(session);
    (StatusCode::CREATED, [("Location", location)], "v=0 answer").into_response()
}

async fn end_whep(
    State(media): State<Shared>,
    Path((_, session)): Path<(String, String)>,
) -> StatusCode {
    if media.lock().expect("media").sessions.remove(&session) {
        StatusCode::OK
    } else {
        StatusCode::NOT_FOUND
    }
}

struct Setup {
    state: AppState,
    media: Shared,
    directory: std::path::PathBuf,
}

/// Starts a stand-in, which serves its API and WebRTC at the same address.
async fn media_server() -> (String, Shared) {
    let media = Shared::default();
    let app = Router::new()
        .route(
            "/v3/info",
            get(async || Json(json!({"version": "v1.23.0"}))),
        )
        .route("/v3/config/global/get", get(server_config))
        .route("/v3/config/paths/list", get(configured))
        .route("/v3/paths/list", get(active))
        .route("/v3/config/paths/add/{name}", post(add))
        .route("/v3/config/paths/delete/{name}", delete(drop_path))
        .route("/{name}/whep", post(whep))
        .route("/{name}/whep/{session}", delete(end_whep))
        .with_state(Arc::clone(&media));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("listener");
    let address = format!("http://{}", listener.local_addr().expect("address"));
    tokio::spawn(async move { axum::serve(listener, app).await.expect("serve") });
    (address, media)
}

impl Setup {
    async fn new() -> Self {
        let (api, media) = media_server().await;

        let directory = std::env::temp_dir().join(format!("rch-video-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&directory).expect("directory");
        save_people(&directory.join("rch.sqlite3"));
        let state = AppState::from_sqlite_path(directory.join("rch.sqlite3"))
            .expect("state")
            .with_api_key(KEY)
            .with_config_path(directory.join("config.ini"));
        let settings = VideoSettings {
            api_url: Some(api.clone()),
            webrtc_url: Some(api),
            publish_url: Some("rtmp://video.example.org:1935".into()),
        };
        let service = VideoService::new(&settings, &state.video.hub_key).expect("settings");
        state.video.replace(service);
        Self {
            state,
            media,
            directory,
        }
    }

    async fn pass(&self) {
        let state = self.state.clone();
        tokio::task::spawn_blocking(move || {
            run_pass(&state, &state.video().expect("video"));
        })
        .await
        .expect("pass");
    }

    async fn call(&self, method: Method, uri: &str, body: Option<Value>) -> (StatusCode, Value) {
        call(&self.state, method, uri, body, Some(KEY)).await
    }

    async fn access(&self, action: &str, path: &str, password: &str) -> StatusCode {
        let body = json!({
            "user": "rch", "password": password, "token": "", "ip": "203.0.113.9",
            "action": action, "path": path, "protocol": "rtmp", "id": "", "query": "",
        });
        call(
            &self.state,
            Method::POST,
            "/internal/video/access",
            Some(body),
            None,
        )
        .await
        .0
    }

    fn events(&self) -> Vec<String> {
        let events = self.state.system_events.read().expect("events");
        events
            .iter()
            .map(|event| event.event_type.clone())
            .filter(|kind| kind.starts_with("video_"))
            .collect()
    }

    /// Destination and announcement of each message that waits for the broker.
    fn queued(&self) -> Vec<(String, VideoAnnouncement)> {
        let path = self.state.sqlite_path.as_deref().expect("path");
        let connection = rusqlite::Connection::open(path).expect("database");
        let mut statement = connection
            .prepare("SELECT payload FROM rch_broker_dispatch WHERE state='pending' ORDER BY rowid")
            .expect("query");
        let payloads = statement
            .query_map([], |row| row.get::<_, String>(0))
            .expect("rows");
        payloads
            .map(|payload| {
                let intent: Value = serde_json::from_str(&payload.expect("row")).expect("json");
                let request = &intent["request"];
                assert_eq!(request["title"], "", "a title costs radio time");
                let fields = request["fields"]["_lxmf_fields_msgpack_b64"].as_str();
                let fields = base64::Engine::decode(
                    &base64::engine::general_purpose::STANDARD,
                    fields.expect("fields"),
                );
                let announcement = decode_video_announcement(&fields.expect("base64"))
                    .expect("valid")
                    .expect("announcement");
                let destination = request["destination"].as_str().expect("destination");
                (destination.to_owned(), announcement)
            })
            .collect()
    }

    /// Makes the recorded absence old enough to count as an end.
    fn age_absence(&self) {
        let path = self.state.sqlite_path.as_deref().expect("path");
        rusqlite::Connection::open(path)
            .expect("database")
            .execute(
                "UPDATE rch_video_streams SET absent_since=absent_since-60",
                [],
            )
            .expect("age");
    }
}

/// Three phones and another app in the stream's team, and a phone in another one.
fn save_people(path: &std::path::Path) {
    let now = crate::unix_now_ms();
    let other_team = r3akt_profile_rch::teams::CANONICAL_TEAMS[1].0;
    let mut snapshot = r3akt_rch_core::RchCore::new().snapshot();
    for team in [TEAM, other_team] {
        snapshot.teams.retain(|known| known.uid != team);
        snapshot.teams.push(r3akt_rch_core::TeamRecord {
            uid: team.into(),
            mission_uid: None,
            mission_uids: Vec::new(),
            color: None,
            team_name: team.into(),
            team_description: String::new(),
            created_ts_ms: now,
            updated_ts_ms: now,
        });
    }
    for (identity, team, client_type, seen) in [
        (PHONE, TEAM, "rem", now),
        (OFFLINE_PHONE, TEAM, "rem", now - 30 * 24 * 3_600_000),
        (PAUSED_PHONE, TEAM, "rem", now),
        (OTHER_APP, TEAM, "generic_lxmf", now),
        (OTHER_TEAM_PHONE, other_team, "rem", now),
    ] {
        snapshot
            .team_members
            .push(r3akt_rch_core::TeamMemberRecord {
                uid: format!("member-{identity}"),
                team_uid: Some(team.into()),
                rns_identity: identity.into(),
                display_name: identity.into(),
                icon: None,
                role: None,
                callsign: None,
                freq: None,
                email: None,
                phone: None,
                modulation: None,
                availability: None,
                certifications: Vec::new(),
                last_active: None,
                client_identities: Vec::new(),
                created_ts_ms: now,
                updated_ts_ms: now,
            });
        snapshot
            .identity_announces
            .push(r3akt_rch_core::IdentityAnnounceRecord {
                destination_hash: identity.into(),
                announced_identity_hash: None,
                display_name: None,
                source_interface: Some("identity".into()),
                announce_capabilities: vec!["r3akt".into(), "emergencymessages".into()],
                client_type: client_type.into(),
                first_seen_ts_ms: seen,
                last_seen_ts_ms: seen,
            });
    }
    snapshot.clients.push(r3akt_rch_core::ClientRecord {
        identity: PAUSED_PHONE.into(),
        first_seen_ts_ms: now,
        last_seen_ts_ms: now,
        nickname: None,
        role: r3akt_rch_core::DEFAULT_ROSTER_ROLE.into(),
        paused: true,
        text_only: false,
        last_chat_ts_ms: None,
    });
    r3akt_rch_core::RchSqliteStore::open(path)
        .expect("store")
        .save_snapshot(&snapshot)
        .expect("people");
}

impl Drop for Setup {
    fn drop(&mut self) {
        if let Err(error) = std::fs::remove_dir_all(&self.directory) {
            eprintln!("test cleanup: {error}");
        }
    }
}

async fn call(
    state: &AppState,
    method: Method,
    uri: &str,
    body: Option<Value>,
    key: Option<&str>,
) -> (StatusCode, Value) {
    let mut request = Request::builder().method(method).uri(uri);
    if let Some(key) = key {
        request = request.header("X-API-Key", key);
    }
    let request = match body {
        Some(body) => request
            .header("Content-Type", "application/json")
            .body(Body::from(body.to_string())),
        None => request.body(Body::empty()),
    }
    .expect("request");
    let response = crate::create_app_with_state(state.clone())
        .oneshot(request)
        .await
        .expect("response");
    let status = response.status();
    let bytes = response
        .into_body()
        .collect()
        .await
        .expect("body")
        .to_bytes();
    let value = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).expect("json")
    };
    (status, value)
}

fn new_stream() -> Option<Value> {
    Some(json!({"name": "Drone 1", "teamUid": TEAM}))
}

#[tokio::test(flavor = "multi_thread")]
async fn a_stream_lives_from_registration_to_removal() {
    let setup = Setup::new().await;
    setup
        .media
        .lock()
        .expect("media")
        .configured
        .insert("someone-else".into(), json!({}));

    let (status, stream) = setup
        .call(Method::POST, "/Video/Streams", new_stream())
        .await;
    assert_eq!(status, StatusCode::CREATED);
    let id = stream["streamId"].as_str().expect("id").to_owned();
    let path = stream["publish"]["path"].as_str().expect("path").to_owned();
    let key = stream["publish"]["key"].as_str().expect("key").to_owned();
    assert_eq!(path, format!("r3v-{id}"));
    assert_eq!(
        stream["publish"]["url"],
        format!("rtmp://video.example.org:1935/{path}?user=rch&pass={key}")
    );

    // The path exists before anyone publishes to it.
    setup.pass().await;
    assert_eq!(
        setup.media.lock().expect("media").configured[&path],
        json!({"source": "publisher"})
    );
    let (_, list) = setup.call(Method::GET, "/Video/Streams", None).await;
    assert_eq!(list["server"]["reachable"], true);
    assert_eq!(list["items"][0]["live"], false);
    assert!(!list.to_string().contains(&key), "the list shows no key");

    setup.media.lock().expect("media").live.insert(path.clone());
    setup.pass().await;
    setup.pass().await;
    let (_, list) = setup.call(Method::GET, "/Video/Streams", None).await;
    assert_eq!(list["items"][0]["live"], true);
    assert_eq!(list["items"][0]["revision"], 1);

    let uri = format!("/Video/Streams/{id}");
    let (status, _) = setup.call(Method::DELETE, &uri, None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(
        setup.access("publish", &path, &key).await,
        StatusCode::FORBIDDEN
    );
    setup.pass().await;
    let left: Vec<String> = setup
        .media
        .lock()
        .expect("media")
        .configured
        .keys()
        .cloned()
        .collect();
    assert_eq!(left, ["someone-else"], "only RCH's own path goes");
    let (status, _) = setup.call(Method::DELETE, &uri, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(
        setup.events(),
        [
            "video_server_ready",
            "video_stream_started",
            "video_stream_ended"
        ]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_restarted_media_server_gets_its_paths_back() {
    let setup = Setup::new().await;
    let (_, stream) = setup
        .call(Method::POST, "/Video/Streams", new_stream())
        .await;
    let path = stream["publish"]["path"].as_str().expect("path").to_owned();
    setup.pass().await;
    setup.media.lock().expect("media").live.insert(path.clone());
    setup.pass().await;

    // An error says nothing about the stream, so it stays live.
    setup.media.lock().expect("media").broken = true;
    setup.pass().await;
    let (_, list) = setup.call(Method::GET, "/Video/Streams", None).await;
    assert_eq!(list["server"]["reachable"], false);
    assert_eq!(list["items"][0]["live"], true);

    *setup.media.lock().expect("media") = Media::default();
    setup.pass().await;
    assert!(
        setup
            .media
            .lock()
            .expect("media")
            .configured
            .contains_key(&path)
    );
    // A short absence is no end yet.
    let (_, list) = setup.call(Method::GET, "/Video/Streams", None).await;
    assert_eq!(list["items"][0]["live"], true);
    setup.age_absence();
    setup.pass().await;
    let (_, list) = setup.call(Method::GET, "/Video/Streams", None).await;
    assert_eq!(list["items"][0]["live"], false);
    assert_eq!(list["items"][0]["revision"], 2);
    assert_eq!(
        setup.events(),
        [
            "video_server_ready",
            "video_stream_started",
            "video_server_error",
            "video_server_ready",
            "video_stream_ended"
        ]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn the_team_hears_of_a_start_and_an_end_once() {
    let setup = Setup::new().await;
    let object = "0123456789abcdef0123456789abcdef";
    let body = json!({"name": "Drone 1", "teamUid": TEAM, "objectId": object});
    let (_, stream) = setup.call(Method::POST, "/Video/Streams", Some(body)).await;
    let path = stream["publish"]["path"].as_str().expect("path").to_owned();
    setup.pass().await;
    assert!(setup.queued().is_empty(), "registered, but not live yet");

    setup.media.lock().expect("media").live.insert(path.clone());
    setup.pass().await;
    setup.pass().await;
    let queued = setup.queued();
    let to: Vec<&str> = queued.iter().map(|(to, _)| to.as_str()).collect();
    assert_eq!(to, [PHONE, OFFLINE_PHONE], "only the team's phones");
    let VideoAnnouncement::Start(start) = &queued[0].1 else {
        panic!("not a start: {queued:?}")
    };
    assert_eq!(start.revision, 1);
    assert_eq!(start.name.as_deref(), Some("Drone 1"));
    assert_eq!(start.object_id.map(hex::encode).as_deref(), Some(object));

    setup.media.lock().expect("media").live.remove(&path);
    setup.pass().await;
    assert_eq!(setup.queued().len(), 2, "a short absence sends nothing");
    setup.age_absence();
    setup.pass().await;
    setup.pass().await;
    let queued = setup.queued();
    assert_eq!(queued.len(), 4);
    for (_, announcement) in &queued[2..] {
        assert!(matches!(announcement, VideoAnnouncement::End(end) if end.revision == 2));
    }

    // The starts never left the hub, so the end takes them out of the queue.
    let state = setup.state.clone();
    tokio::task::spawn_blocking(move || {
        assert!(crate::durable_broker::dispatch(&state).expect("first start"));
        assert!(crate::durable_broker::dispatch(&state).expect("second start"));
    })
    .await
    .expect("dispatch");
    assert_eq!(setup.queued(), queued[2..]);
}

#[tokio::test(flavor = "multi_thread")]
async fn removing_a_live_stream_tells_the_team() {
    let setup = Setup::new().await;
    for live in [false, true] {
        let (_, stream) = setup
            .call(Method::POST, "/Video/Streams", new_stream())
            .await;
        if live {
            let path = stream["publish"]["path"].as_str().expect("path");
            setup.media.lock().expect("media").live.insert(path.into());
            setup.pass().await;
        }
        let id = stream["streamId"].as_str().expect("id");
        let uri = format!("/Video/Streams/{id}");
        setup.call(Method::DELETE, &uri, None).await;
        let ends = setup
            .queued()
            .into_iter()
            .filter(|(_, announcement)| matches!(announcement, VideoAnnouncement::End(_)))
            .count();
        assert_eq!(ends, if live { 2 } else { 0 });
    }

    // The starts of a removed stream are dropped, and its ends still go.
    let path = setup.state.sqlite_path.as_deref().expect("path");
    let mut store = r3akt_rch_core::RchSqliteStore::open(path).expect("store");
    for (start, current) in [(true, false), (false, true)] {
        let metadata =
            json!({"video": {"stream_id": "0000000000000000", "revision": 1, "start": start}});
        let result = still_current(&mut store, PHONE, &metadata).expect("check");
        assert_eq!(result, current);
    }
    assert!(still_current(&mut store, PHONE, &json!({})).expect("other message"));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_wall_learns_who_sends_a_video_and_with_what() {
    let setup = Setup::new().await;
    let create = |device: &str, operator: &str| {
        let mut body = new_stream().expect("body");
        body["device"] = json!(device);
        body["operatorUid"] = json!(operator);
        setup.call(Method::POST, "/Video/Streams", Some(body))
    };
    let member = format!("member-{PHONE}");
    let (status, created) = create("binox", &member).await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(created["operatorName"], PHONE);
    for (device, operator) in [("binox", "nobody"), ("toaster", member.as_str())] {
        let (status, _) = create(device, operator).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    }
    // Both details may be left out.
    setup
        .call(Method::POST, "/Video/Streams", new_stream())
        .await;

    let (_, list) = setup.call(Method::GET, "/Video/Streams", None).await;
    let items = list["items"].as_array().expect("items");
    assert_eq!(items.len(), 2);
    let named = items
        .iter()
        .find(|item| item["streamId"] == created["streamId"])
        .expect("named");
    assert_eq!(named["device"], "binox");
    assert_eq!(named["operatorUid"], member);
    assert_eq!(named["operatorName"], PHONE);
    assert!(named["teamColor"].is_string());
    let plain = items.iter().find(|item| *item != named).expect("plain");
    assert!(plain["device"].is_null() && plain["operatorName"].is_null());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_live_stream_can_be_watched_through_the_hub() {
    let setup = Setup::new().await;
    let (_, stream) = setup
        .call(Method::POST, "/Video/Streams", new_stream())
        .await;
    let id = stream["streamId"].as_str().expect("id");
    let path = stream["publish"]["path"].as_str().expect("path").to_owned();
    let uri = format!("/Video/Streams/{id}/Playback");
    let play = |offer: &str| setup.call(Method::POST, &uri, Some(json!({"offer": offer})));

    let (status, _) = play(OFFER).await;
    assert_eq!(status, StatusCode::CONFLICT, "nobody is sending yet");
    setup.media.lock().expect("media").live.insert(path);
    let (status, body) = play("v=0 other codec").await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(body.to_string().contains("codecs not supported by client"));

    // The wall plays the same stream more than once, each with its own session.
    let (status, first) = play(OFFER).await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(first["answer"], "v=0 answer");
    let (_, second) = play(OFFER).await;
    assert_ne!(first["session"], second["session"]);
    let hub = setup.state.video.hub_key.clone();
    assert!(!first.to_string().contains(&hub));
    let expected = base64::Engine::encode(
        &base64::engine::general_purpose::STANDARD,
        format!("rch:{hub}"),
    );
    let sent = setup.media.lock().expect("media").authorization.clone();
    assert_eq!(sent, Some(format!("Basic {expected}")));

    let session = first["session"].as_str().expect("session");
    for _ in 0..2 {
        let end = format!("{uri}/{session}");
        let (status, _) = setup.call(Method::DELETE, &end, None).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
    }
    assert_eq!(setup.media.lock().expect("media").sessions.len(), 1);

    setup.media.lock().expect("media").broken = true;
    let (status, _) = play(OFFER).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    let body = Some(json!({"offer": OFFER}));
    let (status, _) = call(&setup.state, Method::POST, &uri, body, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let unknown = "/Video/Streams/0000000000000000/Playback";
    let body = Some(json!({"offer": OFFER}));
    let (status, _) = setup.call(Method::POST, unknown, body).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test(flavor = "multi_thread")]
async fn each_key_opens_only_its_own_door() {
    let setup = Setup::new().await;
    let (_, first) = setup
        .call(Method::POST, "/Video/Streams", new_stream())
        .await;
    let (_, second) = setup
        .call(Method::POST, "/Video/Streams", new_stream())
        .await;
    let path = first["publish"]["path"].as_str().expect("path");
    let key = first["publish"]["key"].as_str().expect("key");
    let other = second["publish"]["key"].as_str().expect("key");
    let hub = setup.state.video.hub_key.clone();

    let allowed = StatusCode::NO_CONTENT;
    let denied = StatusCode::FORBIDDEN;
    assert_eq!(setup.access("publish", path, key).await, allowed);
    assert_eq!(setup.access("publish", path, other).await, denied);
    assert_eq!(setup.access("publish", path, KEY).await, denied);
    assert_eq!(setup.access("read", path, key).await, denied);
    assert_eq!(setup.access("read", path, &hub).await, allowed);
    assert_eq!(setup.access("api", "", &hub).await, allowed);
    assert_eq!(setup.access("api", "", key).await, denied);
    assert_eq!(setup.access("playback", path, &hub).await, denied);
    assert_eq!(
        setup.access("publish", path, "").await,
        StatusCode::UNAUTHORIZED
    );

    // RCH sends the same hub key to the control API.
    setup.pass().await;
    let sent = setup.media.lock().expect("media").authorization.clone();
    let expected = base64::Engine::encode(
        &base64::engine::general_purpose::STANDARD,
        format!("rch:{hub}"),
    );
    assert_eq!(sent, Some(format!("Basic {expected}")));
}

#[tokio::test(flavor = "multi_thread")]
async fn registration_needs_the_operator_and_valid_details() {
    let setup = Setup::new().await;
    let (status, _) = call(
        &setup.state,
        Method::POST,
        "/Video/Streams",
        new_stream(),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    for body in [
        json!({"name": "", "teamUid": TEAM}),
        json!({"name": "a name of twenty-five bytes", "teamUid": TEAM}),
        json!({"name": "Drone 1", "teamUid": "nobody"}),
        json!({"name": "Drone 1", "teamUid": TEAM, "objectId": "12"}),
        json!({"name": "Drone 1", "teamUid": TEAM, "key": "mine"}),
    ] {
        let (status, _) = setup
            .call(Method::POST, "/Video/Streams", Some(body.clone()))
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    }
    let (_, list) = setup.call(Method::GET, "/Video/Streams", None).await;
    assert_eq!(list["items"], json!([]));
}

#[tokio::test]
async fn video_is_off_until_a_server_is_configured() {
    let state = AppState::default().with_api_key(KEY);
    let (status, list) = call(&state, Method::GET, "/Video/Streams", None, Some(KEY)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(list["enabled"], false);
    let (status, _) = call(
        &state,
        Method::POST,
        "/Video/Streams",
        new_stream(),
        Some(KEY),
    )
    .await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    let body = json!({"action": "publish", "path": "r3v-0000000000000000", "password": "x"});
    let (status, _) = call(
        &state,
        Method::POST,
        "/internal/video/access",
        Some(body),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
}

#[test]
fn settings_are_checked_before_they_are_used() {
    let build = |api: Option<&str>, webrtc: Option<&str>, publish: Option<&str>| {
        let settings = VideoSettings {
            api_url: api.map(str::to_owned),
            webrtc_url: webrtc.map(str::to_owned),
            publish_url: publish.map(str::to_owned),
        };
        VideoService::new(&settings, "hub-key").map(|service| service.is_some())
    };
    let local = Some("http://127.0.0.1:9997");
    let remote = Some("https://video.example.org");
    assert!(!build(None, None, None).expect("off"));
    assert!(build(local, None, None).expect("local"));
    assert!(build(remote, None, None).expect("remote"));
    assert!(build(local, Some("http://127.0.0.1:8889"), None).expect("playback"));
    assert!(build(local, Some("http://192.0.2.1:8889"), None).is_err());
    assert!(build(None, None, Some("rtmp://host")).is_err());
    assert!(build(Some("http://192.0.2.1:9997"), None, None).is_err());
    assert!(build(remote, None, Some("http://host")).is_err());
}

/// Released clients decode field 13 with these functions and must drop the message.
#[test]
fn released_clients_see_an_event_they_do_not_know() {
    assert_eq!(r3akt_video::FIELD_EVENT, r3akt_profile_rch::FIELD_EVENT);
    let start = r3akt_video::VideoAnnouncement::Start(r3akt_video::VideoStart {
        stream_id: [1; 8],
        revision: 1,
        started_at: 1_798_081_951,
        valid_for_minutes: 30,
        name: Some("Drone 1".into()),
        object_id: Some([2; 16]),
    });
    let end = r3akt_video::VideoAnnouncement::End(r3akt_video::VideoEnd {
        stream_id: [1; 8],
        revision: 2,
    });
    for announcement in [start, end] {
        let fields = r3akt_video::encode_video_announcement(&announcement).expect("encode");
        assert!(r3akt_profile_rch::decode_events(&fields).is_err());
    }
}
