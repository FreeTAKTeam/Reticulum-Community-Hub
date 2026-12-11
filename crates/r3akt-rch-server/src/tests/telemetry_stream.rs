use crate::*;
use axum::body::Body;
use axum::http::{Method, Request};
use futures_util::{SinkExt, StreamExt};
use std::time::Duration;
use tokio::net::TcpListener;
use tokio_tungstenite::connect_async;
use tokio_tungstenite::tungstenite::Message;
use tower::ServiceExt;

#[tokio::test]
async fn telemetry_stream_signals_marker_changes_to_map_followers() {
    let db_path = std::env::temp_dir().join(format!("r3akt-rch-ws-markers-{}.db", Uuid::new_v4()));
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    let state = crate::AppState::from_sqlite_path(&db_path)
        .expect("state")
        .with_api_key("secret");
    let app = crate::create_app_with_state(state.clone());
    let server = tokio::spawn(async move {
        axum::serve(listener, crate::create_app_with_state(state))
            .await
            .expect("server");
    });

    let (socket, _) = connect_async(format!("ws://{addr}/telemetry/stream"))
        .await
        .expect("websocket connect");
    let (mut sink, mut frames) = socket.split();
    let mut next_json = async || -> serde_json::Value {
        let frame = tokio::time::timeout(Duration::from_secs(5), frames.next())
            .await
            .expect("frame in time")
            .expect("frame")
            .expect("frame ok");
        serde_json::from_str(frame.to_text().expect("text")).expect("json")
    };
    sink.send(Message::Text(
        json!({"type":"auth","data":{"api_key":"secret"}})
            .to_string()
            .into(),
    ))
    .await
    .expect("send auth");
    assert_eq!(next_json().await["type"], "auth.ok");
    sink.send(Message::Text(
        json!({"type":"telemetry.subscribe","data":{"since":0}})
            .to_string()
            .into(),
    ))
    .await
    .expect("send subscribe");
    assert_eq!(next_json().await["type"], "telemetry.snapshot");

    let created = app
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/markers")
                .header("X-API-Key", "secret")
                .header(axum::http::header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({"marker_type":"marker","symbol":"marker","name":"Live","lat":1.0,"lon":2.0})
                        .to_string(),
                ))
                .expect("request"),
        )
        .await
        .expect("create response");
    assert!(
        created.status().is_success(),
        "create failed: {}",
        created.status()
    );

    // The marker's own activity telemetry may arrive first; the map needs the signal.
    let mut types = Vec::new();
    while !types.iter().any(|kind| kind == "markers.changed") && types.len() < 5 {
        types.push(
            next_json().await["type"]
                .as_str()
                .unwrap_or_default()
                .to_string(),
        );
    }
    assert!(
        types.iter().any(|kind| kind == "markers.changed"),
        "frames: {types:?}"
    );

    drop(sink);
    server.abort();
    let _ = std::fs::remove_file(db_path);
}
