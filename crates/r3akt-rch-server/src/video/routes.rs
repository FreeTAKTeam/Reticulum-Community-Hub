//! Stream registration for the operator, and the call with which `MediaMTX`
//! asks whether someone may publish, read or use its API.
use axum::extract::rejection::JsonRejection;
use axum::extract::{DefaultBodyLimit, Path, State};
use axum::http::StatusCode;
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use r3akt_profile_rch::teams::{canonical_team_color_for_uid, is_canonical_team_uid};
use r3akt_rch_core::{RchCoreError, RchSqliteStore, VideoStreamRow};
use r3akt_video::mediamtx::{AccessRequest, USER, publish_url, stream_path};
use r3akt_video::{
    StreamTracker, VIDEO_VALID_FOR_MINUTES, VideoAnnouncement, VideoStart,
    encode_video_announcement,
};
use serde::Deserialize;
use serde_json::{Value, json};

use super::worker::record_change;
use super::{VideoService, announce, fixed_hex, new_key, unix_now};
use crate::sqlite_read_helpers::run_sqlite_read_blocking;
use crate::{ApiError, AppState, with_required_core_store_write};

const MAX_STREAMS: usize = 32;
/// What a stream can come from, as the video wall names it.
const DEVICES: [&str; 4] = ["drone", "binox", "nightVision", "camera"];
const MAX_ACCESS_REQUEST_BYTES: usize = 16 * 1024;

pub(crate) fn operator_routes() -> Router<AppState> {
    Router::new()
        .route("/Video/Streams", get(list).post(create))
        .route("/Video/Streams/{stream_id}", delete(remove))
}

/// `MediaMTX` can't send an RCH credential. Each answer rests on a 128-bit key.
pub(crate) fn media_routes() -> Router<AppState> {
    Router::new()
        .route("/internal/video/access", post(access))
        .layer(DefaultBodyLimit::max(MAX_ACCESS_REQUEST_BYTES))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct NewStream {
    name: String,
    team_uid: String,
    object_id: Option<String>,
    device: Option<String>,
    operator_uid: Option<String>,
}

async fn list(State(state): State<AppState>) -> Result<Json<Value>, ApiError> {
    let Some(video) = &state.video else {
        return Ok(Json(
            json!({"enabled": false, "playback": false, "server": null, "items": []}),
        ));
    };
    let server = video
        .status
        .read()
        .map_err(|error| ApiError::Internal(error.to_string()))?
        .clone();
    let items = run_sqlite_read_blocking(&state, "video needs the RCH database", |store| {
        store
            .video_streams()
            .and_then(|streams| {
                streams
                    .iter()
                    .map(|stream| named_stream(store, stream))
                    .collect::<Result<Vec<_>, _>>()
            })
            .map_err(|error| ApiError::Internal(error.to_string()))
    })
    .await?;
    Ok(Json(
        json!({"enabled": true, "playback": video.player.is_some(), "server": server, "items": items}),
    ))
}

/// The only answer that holds the publish key.
async fn create(
    State(state): State<AppState>,
    Json(input): Json<NewStream>,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    let video = state.video()?;
    let row = new_row(input)?;
    let (row, mut stream) =
        run_sqlite_read_blocking(&state, "video needs the RCH database", move |store| {
            let stream =
                named_stream(store, &row).map_err(|error| ApiError::Internal(error.to_string()))?;
            Ok((row, stream))
        })
        .await?;
    if row.operator_uid.is_some() && stream["operatorName"].is_null() {
        return Err(ApiError::Unprocessable(
            "operatorUid is not a team member".into(),
        ));
    }
    let added = with_required_core_store_write(&state, |store| {
        store.insert_video_stream(&row, MAX_STREAMS)
    })?;
    if !added {
        return Err(ApiError::Conflict(format!(
            "The hub holds at most {MAX_STREAMS} video streams. Remove one first."
        )));
    }
    video.changed.notify_one();
    stream["publish"] = publish_json(video, &row);
    Ok((StatusCode::CREATED, Json(stream)))
}

async fn remove(
    State(state): State<AppState>,
    Path(stream_id): Path<String>,
) -> Result<StatusCode, ApiError> {
    let unknown = || ApiError::NotFound("video stream not found".into());
    let stream_id: [u8; 8] = fixed_hex(&stream_id).ok_or_else(unknown)?;
    let worker_state = state.clone();
    let removed = tokio::task::spawn_blocking(move || announce::remove(&worker_state, stream_id))
        .await
        .map_err(|error| ApiError::Internal(error.to_string()))??
        .ok_or_else(unknown)?;
    if let Some((end, recipients)) = &removed.end {
        record_change(&state, &removed.stream, end, *recipients);
    }
    if let Some(video) = &state.video {
        video.changed.notify_one();
    }
    Ok(StatusCode::NO_CONTENT)
}

fn new_row(input: NewStream) -> Result<VideoStreamRow, ApiError> {
    if !is_canonical_team_uid(&input.team_uid) {
        return Err(ApiError::Unprocessable("teamUid is not a team".into()));
    }
    if let Some(device) = &input.device
        && !DEVICES.contains(&device.as_str())
    {
        return Err(ApiError::Unprocessable(format!(
            "device must be one of {}",
            DEVICES.join(", ")
        )));
    }
    let object_id = input
        .object_id
        .map(|text| {
            fixed_hex(&text).ok_or_else(|| {
                ApiError::Unprocessable("objectId must be 32 hexadecimal digits".into())
            })
        })
        .transpose()?;
    let stream_id: [u8; 8] =
        fixed_hex(&new_key()[..16]).ok_or_else(|| ApiError::Internal("random stream ID".into()))?;
    let created_at = unix_now()?;
    // The message format owns the rules for a name.
    encode_video_announcement(&VideoAnnouncement::Start(VideoStart {
        stream_id,
        revision: 1,
        started_at: created_at,
        valid_for_minutes: VIDEO_VALID_FOR_MINUTES,
        name: Some(input.name.clone()),
        object_id,
    }))
    .map_err(|error| ApiError::Unprocessable(error.to_string()))?;
    Ok(VideoStreamRow {
        stream_id,
        publish_key: new_key(),
        name: input.name,
        team_uid: input.team_uid,
        object_id,
        device: input.device,
        operator_uid: input.operator_uid,
        created_at,
        tracker: StreamTracker::default(),
    })
}

fn named_stream(store: &RchSqliteStore, row: &VideoStreamRow) -> Result<Value, RchCoreError> {
    let operator = match &row.operator_uid {
        Some(uid) => store.team_member_name(uid)?,
        None => None,
    };
    let mut stream = stream_json(row);
    stream["operatorName"] = json!(operator);
    Ok(stream)
}

fn stream_json(row: &VideoStreamRow) -> Value {
    let live = row.tracker.live;
    json!({
        "streamId": hex::encode(row.stream_id),
        "name": row.name,
        "teamUid": row.team_uid,
        "teamColor": canonical_team_color_for_uid(&row.team_uid),
        "device": row.device,
        "operatorUid": row.operator_uid,
        "objectId": row.object_id.map(hex::encode),
        "createdAt": row.created_at,
        "live": live.is_some(),
        "startedAt": live.map(|live| live.started_at),
        "revision": row.tracker.revision,
    })
}

fn publish_json(video: &VideoService, row: &VideoStreamRow) -> Value {
    json!({
        "path": stream_path(row.stream_id),
        "user": USER,
        "key": row.publish_key,
        "url": video
            .publish_address
            .as_ref()
            .map(|base| publish_url(base, row.stream_id, &row.publish_key)),
    })
}

/// 204 allows, 401 asks for credentials and anything else forbids.
async fn access(
    State(state): State<AppState>,
    request: Result<Json<AccessRequest>, JsonRejection>,
) -> Result<StatusCode, ApiError> {
    let video = state.video()?;
    let Json(request) = request.map_err(|error| ApiError::BadRequest(error.body_text()))?;
    // Only a path of RCH's own form is worth a look in the database.
    let stream = match request.stream_id() {
        Some(stream_id) => {
            run_sqlite_read_blocking(&state, "video needs the RCH database", move |store| {
                store
                    .video_stream(&stream_id)
                    .map_err(|error| ApiError::Internal(error.to_string()))
            })
            .await?
        }
        None => None,
    };
    let publish_key = stream.as_ref().map(|stream| stream.publish_key.as_str());
    let status = request.answer(publish_key, &video.hub_key).status_code();
    StatusCode::from_u16(status).map_err(|error| ApiError::Internal(error.to_string()))
}

pub(crate) fn openapi_streams() -> Value {
    json!({
        "get": {
            "summary": "Registered video streams, whether each is live, and the state of the video server.",
            "responses": {"200": {"description": "Streams without their publish keys. enabled is false when no video server is configured, and playback is false when it can't be watched through this hub."}}
        },
        "post": {
            "summary": "Register a video stream and get the address and key to publish it with.",
            "requestBody": {"required": true, "content": {"application/json": {"schema": {
                "type": "object",
                "additionalProperties": false,
                "required": ["name", "teamUid"],
                "properties": {
                    "name": {"type": "string", "description": "1 to 24 bytes of UTF-8"},
                    "teamUid": {"type": "string"},
                    "objectId": {"type": ["string", "null"], "pattern": "^[0-9a-fA-F]{32}$"},
                    "device": {"type": ["string", "null"], "enum": ["drone", "binox", "nightVision", "camera", null]},
                    "operatorUid": {"type": ["string", "null"], "description": "UID of the team member who handles the device"}
                }
            }}}},
            "responses": {
                "201": {"description": "The stream with its publish path, user, key and address. The key is shown only here."},
                "409": {"description": "The hub already holds the most streams it accepts."},
                "422": {"description": "Invalid name, team, map object, device or operator."},
                "503": {"description": "No video server is configured."}
            }
        }
    })
}

pub(crate) fn openapi_stream() -> Value {
    json!({
        "delete": {
            "summary": "Remove a video stream. Its key is refused from now on, and its path leaves the video server.",
            "parameters": [crate::openapi_path_parameter("stream_id")],
            "responses": {
                "204": {"description": "Removed."},
                "404": {"description": "No such stream."}
            }
        }
    })
}
