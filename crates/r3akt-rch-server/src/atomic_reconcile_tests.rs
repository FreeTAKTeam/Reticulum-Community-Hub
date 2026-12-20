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

    // Atomic rights batch apply (valid + invalid atomic rollback)
    let bad_batch = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/r3akt/rights/batch")
                .header("X-API-Key", "secret")
                .header(axum::http::header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    r#"{"mission_access_changes":[{"action":"assign","mission_uid":"m-http-atomic","subject_type":"team_member","subject_id":"member-http","role":"MISSION_OWNER"}],"grant_changes":[{"action":"invalid","subject_type":"team_member","subject_id":"member-http","operation":"mission.registry.log.read","scope_type":"global"}]}"#,
                ))
                .expect("req"),
        )
        .await
        .expect("res");
    assert_eq!(bad_batch.status(), StatusCode::BAD_REQUEST);

    let ok_batch = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/r3akt/rights/batch")
                .header("X-API-Key", "secret")
                .header(axum::http::header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    r#"{"mission_access_changes":[{"action":"assign","mission_uid":"m-http-atomic","subject_type":"team_member","subject_id":"member-http","role":"MISSION_OWNER"}],"grant_changes":[{"action":"grant","subject_type":"team_member","subject_id":"member-http","operation":"mission.registry.log.read","scope_type":"mission","scope_id":"m-http-atomic"}]}"#,
                ))
                .expect("req"),
        )
        .await
        .expect("res");
    assert_eq!(ok_batch.status(), StatusCode::OK);
    let batch_bytes = ok_batch
        .into_body()
        .collect()
        .await
        .expect("body")
        .to_bytes();
    let batch_payload: serde_json::Value = serde_json::from_slice(&batch_bytes).expect("json");
    assert_eq!(
        batch_payload["applied_mission_access"]
            .as_array()
            .map(Vec::len),
        Some(1)
    );
    assert_eq!(
        batch_payload["applied_grants"].as_array().map(Vec::len),
        Some(1)
    );

    // Atomic assignment with missing task fails atomically (no orphaned asset).
    let bad_assign_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/r3akt/assignments/assign")
                .header("X-API-Key", "secret")
                .header(axum::http::header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    r#"{"mission_uid":"m-http-atomic","task_uid":"missing-task","team_member_uid":"member-http","team_member_rns_identity":"bb22","default_asset_name":"ORPHAN-HTTP"}"#,
                ))
                .expect("req"),
        )
        .await
        .expect("res");
    assert_eq!(bad_assign_res.status(), StatusCode::NOT_FOUND);

    // Create checklist + task, then run atomic assignment with auto-asset provisioning.
    let cl_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/checklists")
                .header("X-API-Key", "secret")
                .header(axum::http::header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    r#"{"name":"HTTP Checklist","mission_uid":"m-http-atomic","created_by_team_member_rns_identity":"bb22","columns":[{"column_name":"Due","column_type":"RELATIVE_TIME","column_editable":false,"is_removable":false,"system_key":"DUE_RELATIVE_DTG"},{"column_name":"Task","column_type":"SHORT_STRING"}]}"#,
                ))
                .expect("req"),
        )
        .await
        .expect("res");
    assert_eq!(cl_res.status(), StatusCode::OK);
    let cl_bytes = cl_res.into_body().collect().await.expect("body").to_bytes();
    let cl_payload: serde_json::Value = serde_json::from_slice(&cl_bytes).expect("json");
    let checklist_uid = cl_payload["uid"].as_str().expect("checklist uid");

    let task_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/checklists/{checklist_uid}/tasks"))
                .header("X-API-Key", "secret")
                .header(axum::http::header::CONTENT_TYPE, "application/json")
                .body(Body::from(r#"{"number":1,"legacy_value":"Check link"}"#))
                .expect("req"),
        )
        .await
        .expect("res");
    assert_eq!(task_res.status(), StatusCode::OK);
    let task_bytes = task_res
        .into_body()
        .collect()
        .await
        .expect("body")
        .to_bytes();
    let task_payload: serde_json::Value = serde_json::from_slice(&task_bytes).expect("json");
    let task_uid = task_payload["tasks"][0]["task_uid"]
        .as_str()
        .expect("task_uid")
        .to_string();

    let assign_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/r3akt/assignments/assign")
                .header("X-API-Key", "secret")
                .header(axum::http::header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "mission_uid": "m-http-atomic",
                        "task_uid": task_uid,
                        "team_member_uid": "member-http",
                        "team_member_rns_identity": "bb22",
                        "default_asset_name": "ASSET-HTTP"
                    })
                    .to_string(),
                ))
                .expect("req"),
        )
        .await
        .expect("res");
    assert_eq!(assign_res.status(), StatusCode::OK);
    let assign_bytes = assign_res
        .into_body()
        .collect()
        .await
        .expect("body")
        .to_bytes();
    let assign_payload: serde_json::Value = serde_json::from_slice(&assign_bytes).expect("json");
    let provisioned_uid = assign_payload["asset"]["asset_uid"]
        .as_str()
        .expect("provisioned asset uid");
    assert_eq!(assign_payload["asset"]["name"], "ASSET-HTTP");
    assert_eq!(
        assign_payload["assignment"]["assets"],
        json!([provisioned_uid])
    );

    let _cleanup = std::fs::remove_dir_all(test_dir);
}
