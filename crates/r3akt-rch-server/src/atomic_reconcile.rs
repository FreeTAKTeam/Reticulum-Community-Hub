use super::{
    ApiError, AppState, Json, Path, State, Value, fanout_mission_zone_link_to_recipients, json,
    r3akt_command, r3akt_mission_not_found, r3akt_team_member_not_found, record_system_event,
};

pub(super) async fn replace_r3akt_mission_zones(
    State(state): State<AppState>,
    Path(mission_uid): Path<String>,
    Json(body): Json<Value>,
) -> Result<Json<Value>, ApiError> {
    if state.sqlite_path.is_none() {
        return Err(r3akt_mission_not_found(&mission_uid));
    }
    let before = r3akt_command(
        &state,
        "mission.registry.mission.get",
        json!({ "mission_uid": mission_uid }),
    )?;
    let previous_zones: std::collections::BTreeSet<String> = before
        .get("zones")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(ToString::to_string)
                .collect()
        })
        .unwrap_or_default();

    let zone_ids = body.get("zone_ids").cloned().unwrap_or(Value::Null);
    if !zone_ids.is_array() {
        return Err(ApiError::BadRequest(
            "zone_ids must be an array of strings".to_string(),
        ));
    }
    let payload = r3akt_command(
        &state,
        "mission.registry.mission.zones.replace",
        json!({ "mission_uid": mission_uid, "zone_ids": zone_ids }),
    )?;

    let current_zones: std::collections::BTreeSet<String> = payload
        .get("zones")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(ToString::to_string)
                .collect()
        })
        .unwrap_or_default();

    for zone_id in current_zones.difference(&previous_zones) {
        let fanout = fanout_mission_zone_link_to_recipients(
            &state,
            "mission.registry.mission.zone.linked",
            &mission_uid,
            zone_id,
            &payload,
        )?;
        record_system_event(
            &state,
            "mission.registry.mission.zone.linked",
            "Mission zone link notification",
            json!({
                "mission_uid": mission_uid,
                "zone_id": zone_id,
                "recipient_fanout": fanout,
            }),
        )?;
    }
    for zone_id in previous_zones.difference(&current_zones) {
        let fanout = fanout_mission_zone_link_to_recipients(
            &state,
            "mission.registry.mission.zone.unlinked",
            &mission_uid,
            zone_id,
            &payload,
        )?;
        record_system_event(
            &state,
            "mission.registry.mission.zone.unlinked",
            "Mission zone unlink notification",
            json!({
                "mission_uid": mission_uid,
                "zone_id": zone_id,
                "recipient_fanout": fanout,
            }),
        )?;
    }

    Ok(Json(payload))
}

pub(super) async fn replace_r3akt_team_member_clients(
    Path(team_member_uid): Path<String>,
    State(state): State<AppState>,
    Json(body): Json<Value>,
) -> Result<Json<Value>, ApiError> {
    if state.sqlite_path.is_none() {
        return Err(r3akt_team_member_not_found(&team_member_uid));
    }
    let client_identities = body
        .get("client_identities")
        .cloned()
        .unwrap_or(Value::Null);
    if !client_identities.is_array() {
        return Err(ApiError::BadRequest(
            "client_identities must be an array of strings".to_string(),
        ));
    }
    r3akt_command(
        &state,
        "mission.registry.team_member.clients.replace",
        json!({
            "team_member_uid": team_member_uid,
            "client_identities": client_identities
        }),
    )
    .map(Json)
}

pub(super) async fn apply_r3akt_rights_batch(
    State(state): State<AppState>,
    Json(body): Json<Value>,
) -> Result<Json<Value>, ApiError> {
    if state.sqlite_path.is_none() {
        return Err(ApiError::ServiceUnavailable(
            "R3AKT HTTP writes unavailable".to_string(),
        ));
    }
    if !body.is_object() {
        return Err(ApiError::BadRequest(
            "rights batch payload must be a JSON object".to_string(),
        ));
    }
    r3akt_command(&state, "mission.registry.rights.batch.apply", body).map(Json)
}

pub(super) async fn assign_r3akt_task_with_asset(
    State(state): State<AppState>,
    Json(body): Json<Value>,
) -> Result<Json<Value>, ApiError> {
    if state.sqlite_path.is_none() {
        return Err(ApiError::ServiceUnavailable(
            "R3AKT HTTP writes unavailable".to_string(),
        ));
    }
    if !body.is_object() {
        return Err(ApiError::BadRequest(
            "assignment payload must be a JSON object".to_string(),
        ));
    }
    r3akt_command(
        &state,
        "mission.registry.assignment.assign_with_asset",
        body,
    )
    .map(Json)
}

pub(super) fn insert_zone_geometry_fields(payload: &mut Value, points: &[super::ZonePointRecord]) {
    let geo_points: Vec<r3akt_map_core::zone_geometry::ZoneGeoPoint> = points
        .iter()
        .map(|point| r3akt_map_core::zone_geometry::ZoneGeoPoint {
            lat: point.lat,
            lon: point.lon,
        })
        .collect();
    if let (Some(metrics), Some(map)) = (
        r3akt_map_core::zone_geometry::compute_zone_metrics(&geo_points),
        payload.as_object_mut(),
    ) {
        map.insert("area_m2".to_string(), json!(metrics.area_m2));
        map.insert(
            "centroid".to_string(),
            json!({ "lat": metrics.centroid.lat, "lon": metrics.centroid.lon }),
        );
    }
}
