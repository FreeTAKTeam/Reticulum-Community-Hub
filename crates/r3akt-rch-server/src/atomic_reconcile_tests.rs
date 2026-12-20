#[tokio::test]
async fn atomic_replace_mission_zones_and_team_member_clients_http() {
    let test_dir = std::env::temp_dir().join(format!(
        "rch-atomic-reconcile-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("epoch")
            .as_nanos()
    ));
    std::fs::create_dir_all(&test_dir).expect("temp dir");
    let db_path = test_dir.join("rch.sqlite");
    let app = crate::create_app_with_state(
        crate::AppState::from_sqlite_path(db_path)
            .expect("sqlite state")
            .with_api_key("secret"),
    );

    let create_zone = |name: &str| {
        let app = app.clone();
        let body = json!({
            "name": name,
            "points": [
                {"lat": 45.0, "lon": -75.0},
                {"lat": 45.1, "lon": -75.0},
                {"lat": 45.1, "lon": -74.9}
            ]
        })
        .to_string();
        async move {
            let res = app
                .oneshot(
                    Request::builder()
                        .method(Method::POST)
                        .uri("/api/zones")
                        .header("X-API-Key", "secret")
                        .header(axum::http::header::CONTENT_TYPE, "application/json")
                        .body(Body::from(body))
                        .expect("req"),
                )
                .await
                .expect("res");
            assert_eq!(res.status(), StatusCode::CREATED);
            let bytes = res.into_body().collect().await.expect("body").to_bytes();
            let payload: serde_json::Value = serde_json::from_slice(&bytes).expect("json");
            payload["zone_id"].as_str().expect("zone_id").to_string()
        }
    };

    let zone_a = create_zone("Zone A").await;
    let zone_b = create_zone("Zone B").await;

    // Verify GET /api/zones exposes authoritative Rust-computed area_m2 and centroid.
    let zones_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri("/api/zones")
                .header("X-API-Key", "secret")
                .body(Body::empty())
                .expect("req"),
        )
        .await
        .expect("res");
    assert_eq!(zones_res.status(), StatusCode::OK);
    let zones_bytes = zones_res
        .into_body()
        .collect()
        .await
        .expect("body")
        .to_bytes();
    let zones_json: serde_json::Value = serde_json::from_slice(&zones_bytes).expect("json");
    let zone_a_entry = zones_json
        .as_array()
        .expect("zones array")
        .iter()
        .find(|entry| entry["zone_id"].as_str() == Some(zone_a.as_str()))
        .expect("zone_a entry");
    assert!(
        zone_a_entry["area_m2"].as_f64().unwrap_or(0.0) > 1_000_000.0,
        "expected positive area_m2 on zone: {zone_a_entry}"
    );
    assert!(zone_a_entry["centroid"]["lat"].as_f64().is_some());
    assert!(zone_a_entry["centroid"]["lon"].as_f64().is_some());

    let mission_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/r3akt/missions")
                .header("X-API-Key", "secret")
                .header(axum::http::header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    r#"{"uid":"m-http-atomic","mission_name":"HTTP Atomic"}"#,
                ))
                .expect("req"),
        )
        .await
        .expect("res");
    assert_eq!(mission_res.status(), StatusCode::OK);

    // Link zone_a first via PUT /zones
    let first_put = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::PUT)
                .uri("/api/r3akt/missions/m-http-atomic/zones")
                .header("X-API-Key", "secret")
                .header(axum::http::header::CONTENT_TYPE, "application/json")
                .body(Body::from(json!({ "zone_ids": [zone_a] }).to_string()))
                .expect("req"),
        )
        .await
        .expect("res");
    let first_put_status = first_put.status();
    let first_put_body = first_put
        .into_body()
        .collect()
        .await
        .expect("body")
        .to_bytes();
    assert_eq!(
        first_put_status,
        StatusCode::OK,
        "first_put body: {}",
        String::from_utf8_lossy(&first_put_body)
    );

    // Attempt invalid batch replace (contains missing zone) -> 404, zone_a remains intact.
    let bad_put = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::PUT)
                .uri("/api/r3akt/missions/m-http-atomic/zones")
                .header("X-API-Key", "secret")
                .header(axum::http::header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({ "zone_ids": [zone_b, "does-not-exist"] }).to_string(),
                ))
                .expect("req"),
        )
        .await
        .expect("res");
    assert_eq!(bad_put.status(), StatusCode::NOT_FOUND);

    // Valid batch replace swaps zone_a -> zone_b atomically.
    let swap_put = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::PUT)
                .uri("/api/r3akt/missions/m-http-atomic/zones")
                .header("X-API-Key", "secret")
                .header(axum::http::header::CONTENT_TYPE, "application/json")
                .body(Body::from(json!({ "zone_ids": [zone_b] }).to_string()))
                .expect("req"),
        )
        .await
        .expect("res");
    assert_eq!(swap_put.status(), StatusCode::OK);
    let bytes = swap_put
        .into_body()
        .collect()
        .await
        .expect("body")
        .to_bytes();
    let payload: serde_json::Value = serde_json::from_slice(&bytes).expect("json");
    assert_eq!(payload["zones"], json!([zone_b]));

    // Team + member + PUT /clients
    let _ = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/r3akt/teams")
                .header("X-API-Key", "secret")
                .header(axum::http::header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    r#"{"uid":"team-http","team_name":"Bravo","mission_uid":"m-http-atomic"}"#,
                ))
                .expect("req"),
        )
        .await
        .expect("res");
    let _ = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/r3akt/team-members")
                .header("X-API-Key", "secret")
                .header(axum::http::header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    r#"{"uid":"member-http","team_uid":"team-http","rns_identity":"bb22","display_name":"Op Two"}"#,
                ))
                .expect("req"),
        )
        .await
        .expect("res");

    let clients_put = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::PUT)
                .uri("/api/r3akt/team-members/member-http/clients")
                .header("X-API-Key", "secret")
                .header(axum::http::header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    r#"{"client_identities":["CLIENT-2","client-1","client-2"]}"#,
                ))
                .expect("req"),
        )
        .await
        .expect("res");
    assert_eq!(clients_put.status(), StatusCode::OK);
    let bytes = clients_put
        .into_body()
        .collect()
        .await
        .expect("body")
        .to_bytes();
    let payload: serde_json::Value = serde_json::from_slice(&bytes).expect("json");
    assert_eq!(payload["client_identities"], json!(["client-1", "client-2"]));

    let _cleanup = std::fs::remove_dir_all(test_dir);
}
