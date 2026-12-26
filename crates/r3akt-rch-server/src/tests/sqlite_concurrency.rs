//! Requests share pooled connections and keep the async threads and projections free.
use super::*;
use crate::{AppState, commit_order, durable_broker};
use std::path::{Path, PathBuf};

fn fixture() -> (AppState, PathBuf) {
    let directory = std::env::temp_dir().join(format!("rch-concurrency-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir(&directory).expect("directory");
    let state = AppState::from_sqlite_path(directory.join("state.db")).expect("state");
    (state.with_api_key("secret"), directory)
}

fn database(directory: &Path) -> Connection {
    Connection::open(directory.join("state.db")).expect("connection")
}

fn request(method: Method, uri: &str, body: String) -> Request<Body> {
    Request::builder()
        .method(method)
        .uri(uri)
        .header("X-API-Key", "secret")
        .header("content-type", "application/json")
        .body(Body::from(body))
        .expect("request")
}

fn topic(id: &str) -> String {
    json!({"TopicID": id, "TopicName": id, "TopicPath": id}).to_string()
}

fn message(destination: Option<&str>) -> crate::OutboundMessageRecord {
    crate::OutboundMessageRecord {
        message_id: uuid::Uuid::new_v4().to_string(),
        topic_id: None,
        destination: destination.map(str::to_string),
        sender: "northbound".into(),
        content: "hello".into(),
        delivery_mode: r3akt_rch_core::DeliveryMode::Targeted,
        delivery_method: "auto".into(),
        delivery_policy_reason: "sdk_owned".into(),
        delivery_state: "queued".into(),
        delivery_metadata: json!({}),
        created_ts_ms: 1,
        attachments: Vec::new(),
    }
}

/// One async thread, so any request that blocks it would stall every other one.
#[tokio::test]
async fn reads_answer_while_a_write_waits_for_the_database() {
    let (state, directory) = fixture();
    let app = crate::create_app_with_state(state.clone());
    let holder = database(&directory);
    holder.execute_batch("BEGIN IMMEDIATE").expect("reserve");
    let write = tokio::spawn(
        app.clone()
            .oneshot(request(Method::POST, "/Topic", topic("ops"))),
    );
    while state.commit_order.try_lock().is_ok() {
        tokio::time::sleep(Duration::from_millis(2)).await;
    }
    let started = Instant::now();
    for path in [
        "/Topic",
        "/Client",
        "/Status",
        "/Events",
        "/api/r3akt/missions",
    ] {
        let response = app
            .clone()
            .oneshot(request(Method::GET, path, String::new()))
            .await
            .expect("response");
        assert_eq!(response.status(), StatusCode::OK, "{path}");
    }
    assert!(!write.is_finished(), "the write was still waiting");
    assert!(
        started.elapsed() < Duration::from_millis(900),
        "{:?}",
        started.elapsed()
    );
    assert!(state.topics.read().expect("topics").is_empty());
    holder.execute_batch("COMMIT").expect("release");
    let response = write.await.expect("task").expect("response");
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(state.topics.read().expect("topics").len(), 1);
    drop((app, state, holder));
    std::fs::remove_dir_all(directory).expect("cleanup");
}

#[tokio::test]
async fn an_oversized_body_is_still_refused() {
    let (state, directory) = fixture();
    let response = crate::create_app_with_state(state)
        .oneshot(request(Method::POST, "/Topic", "x".repeat(3 * 1024 * 1024)))
        .await
        .expect("response");
    assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);
    std::fs::remove_dir_all(directory).expect("cleanup");
}

#[test]
fn a_queued_message_and_its_event_are_one_transaction() {
    let (state, directory) = fixture();
    let connection = database(&directory);
    connection
        .execute_batch(
            "CREATE TRIGGER deny_event BEFORE INSERT ON rch_system_events
             BEGIN SELECT RAISE(ABORT, 'fixture failure'); END;",
        )
        .expect("failure trigger");
    let peer = Some("00112233445566778899aabbccddeeff");
    let count = |table: &str| {
        connection
            .query_row(&format!("SELECT count(*) FROM {table}"), [], |row| {
                row.get::<_, i64>(0)
            })
            .expect("count")
    };
    for destination in [peer, None] {
        assert!(durable_broker::queue_northbound(&state, message(destination)).is_err());
    }
    assert_eq!(
        (count("rch_messages"), count("rch_broker_dispatch")),
        (0, 0)
    );
    assert!(state.messages.read().expect("messages").is_empty());
    assert!(state.system_events.read().expect("events").is_empty());

    connection
        .execute_batch("DROP TRIGGER deny_event")
        .expect("repair");
    durable_broker::queue_northbound(&state, message(peer)).expect("queued");
    // Without recipients the message is kept as failed, with both events.
    durable_broker::queue_northbound(&state, message(None)).expect("recorded");
    let kinds = state
        .system_events
        .read()
        .expect("events")
        .iter()
        .map(|event| event.event_type.clone())
        .collect::<Vec<_>>();
    assert_eq!(kinds, ["message_sent", "message_sent", "message_failed"]);
    assert_eq!(count("rch_system_events"), 3);
    assert_eq!(
        (count("rch_messages"), count("rch_broker_dispatch")),
        (2, 1)
    );
    drop((state, connection));
    std::fs::remove_dir_all(directory).expect("cleanup");
}

#[tokio::test]
async fn queueing_a_message_wakes_the_dispatch_lane() {
    let (state, directory) = fixture();
    let dispatch = &state.broker_lane_wakeups[2];
    let idle = tokio::time::timeout(Duration::from_millis(20), dispatch.notified()).await;
    assert!(idle.is_err());
    durable_broker::queue_northbound(&state, message(Some("00112233445566778899aabbccddeeff")))
        .expect("queued");
    tokio::time::timeout(Duration::from_millis(20), dispatch.notified())
        .await
        .expect("woken without waiting for the fallback poll");
    drop(state);
    std::fs::remove_dir_all(directory).expect("cleanup");
}

#[test]
fn a_nested_projection_commit_is_refused_instead_of_hanging() {
    let state = AppState::default();
    let order = commit_order::begin(&state).expect("first");
    assert!(commit_order::begin(&state).is_err());
    drop(order);
    assert!(commit_order::begin(&state).is_ok());
}

/// Idle pooled connections must not keep erased data or block the purge.
#[tokio::test]
async fn a_purge_closes_every_pooled_connection() {
    let (state, directory) = fixture();
    let app = crate::create_app_with_state(state.clone());
    for (method, body) in [(Method::POST, topic("ops")), (Method::GET, String::new())] {
        let response = app
            .clone()
            .oneshot(request(method, "/Topic", body))
            .await
            .expect("response");
        assert_eq!(response.status(), StatusCode::OK);
    }
    let read = request(Method::GET, "/api/r3akt/missions", String::new());
    assert_eq!(
        app.clone().oneshot(read).await.expect("response").status(),
        StatusCode::OK
    );
    state.kill_switch.write().expect("kill switch").mode = crate::KillSwitchRuntimeMode::Deleting;
    let purge = state.clone();
    tokio::task::spawn_blocking(move || crate::run_kill_switch_purge_worker(purge))
        .await
        .expect("purge");
    let runtime = state.kill_switch.read().expect("kill switch").clone();
    assert_eq!(
        runtime.mode,
        crate::KillSwitchRuntimeMode::Completed,
        "{:?}",
        runtime.last_error
    );
    #[cfg(target_os = "linux")]
    {
        let open = std::fs::read_dir("/proc/self/fd")
            .expect("descriptors")
            .filter_map(|entry| std::fs::read_link(entry.ok()?.path()).ok())
            .filter(|target| target.starts_with(&directory))
            .collect::<Vec<_>>();
        assert!(open.is_empty(), "{open:?}");
    }
    assert!(!directory.join("state.db").exists());
    drop((app, state));
    std::fs::remove_dir_all(directory).expect("cleanup");
}
