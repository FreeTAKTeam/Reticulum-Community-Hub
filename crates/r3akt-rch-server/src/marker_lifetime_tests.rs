#[tokio::test]
async fn marker_create_ttl_seconds_sets_when_the_marker_goes_stale() {
    let app = crate::create_app_with_state(crate::AppState::default().with_api_key("secret"));
    let created = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/markers")
                .header("X-API-Key", "secret")
                .header(axum::http::header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    r#"{"type":"marker","symbol":"marker","name":"Roadblock","lat":45.1,"lon":-63.2,"ttl_seconds":3600}"#,
                ))
                .expect("request"),
        )
        .await
        .expect("create response");
    assert_eq!(created.status(), StatusCode::CREATED);

    let listed = app
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri("/api/markers")
                .header("X-API-Key", "secret")
                .body(Body::empty())
                .expect("request"),
        )
        .await
        .expect("list response");
    let body = listed.into_body().collect().await.expect("body").to_bytes();
    let payload: serde_json::Value = serde_json::from_slice(&body).expect("json");
    let ms = |value: &serde_json::Value| {
        crate::unix_ms_from_iso8601(value.as_str().expect("timestamp")).expect("timestamp")
    };
    assert_eq!(
        ms(&payload[0]["stale_at"]) - ms(&payload[0]["updated_at"]),
        3_600_000
    );
}
