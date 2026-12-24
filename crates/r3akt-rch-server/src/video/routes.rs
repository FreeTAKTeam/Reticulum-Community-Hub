//! Stream registration for the operator, and the call with which `MediaMTX`
//! asks whether someone may publish, read or use its API.
use axum::extract::rejection::JsonRejection;
use axum::extract::{DefaultBodyLimit, Path, State};
use axum::http::StatusCode;
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use r3akt_profile_rch::teams::is_canonical_team_uid;
use r3akt_rch_core::VideoStreamRow;
use r3akt_video::mediamtx::{AccessRequest, USER, publish_url, stream_path};
use r3akt_video::{
    StreamTracker, VIDEO_VALID_FOR_MINUTES, VideoAnnouncement, VideoStart,
    encode_video_announcement,
};
use serde::Deserialize;
use serde_json::{Value, json};

use super::worker::record_change;
use super::{VideoService, new_key, unix_now};
use crate::sqlite_read_helpers::run_sqlite_read_blocking;
use crate::{ApiError, AppState, with_required_core_store_write};

const MAX_STREAMS: usize = 32;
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
}

async fn list(State(state): State<AppState>) -> Result<Json<Value>, ApiError> {
    let Some(video) = &state.video else {
        return Ok(Json(json!({"enabled": false, "server": null, "items": []})));
    };
    let server = video
        .status
        .read()
        .map_err(|error| ApiError::Internal(error.to_string()))?
        .clone();
    let streams = run_sqlite_read_blocking(&state, "video needs the RCH database", |store| {
        store
            .video_streams()
            .map_err(|error| ApiError::Internal(error.to_string()))
    })
    .await?;
    let items: Vec<Value> = streams.iter().map(stream_json).collect();
    Ok(Json(
        json!({"enabled": true, "server": server, "items": items}),
    ))
}

/// The only answer that holds the publish key.
async fn create(
    State(state): State<AppState>,
    Json(input): Json<NewStream>,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    let video = state.video()?;
    let row = new_row(input)?;
    let added = with_required_core_store_write(&state, |store| {
        store.insert_video_stream(&row, MAX_STREAMS)
    })?;
    if !added {
        return Err(ApiError::Conflict(format!(
            "The hub holds at most {MAX_STREAMS} video streams. Remove one first."
        )));
    }
    video.changed.notify_one();
    let mut stream = stream_json(&row);
    stream["publish"] = publish_json(video, &row);
    Ok((StatusCode::CREATED, Json(stream)))
}

async fn remove(
    State(state): State<AppState>,
    Path(stream_id): Path<String>,
) -> Result<StatusCode, ApiError> {
    let unknown = || ApiError::NotFound("video stream not found".into());
    let stream_id: [u8; 8] = fixed_hex(&stream_id).ok_or_else(unknown)?;
    let mut removed =
        with_required_core_store_write(&state, |store| store.delete_video_stream(&stream_id))?
            .ok_or_else(unknown)?;
    if removed.tracker.live.is_some() {
        let end = removed
            .tracker
            .end(stream_id)
            .map_err(|error| ApiError::Internal(error.to_string()))?;
        record_change(&state, &removed, &end);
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
        created_at,
        tracker: StreamTracker::default(),
    })
}

fn stream_json(row: &VideoStreamRow) -> Value {
    let live = row.tracker.live;
    json!({
        "streamId": hex::encode(row.stream_id),
        "name": row.name,
        "teamUid": row.team_uid,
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

fn fixed_hex<const N: usize>(text: &str) -> Option<[u8; N]> {
    let mut bytes = [0; N];
    hex::decode_to_slice(text, &mut bytes).ok()?;
    Some(bytes)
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
            "responses": {"200": {"description": "Streams without their publish keys. enabled is false when no video server is configured."}}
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
                    "objectId": {"type": ["string", "null"], "pattern": "^[0-9a-fA-F]{32}$"}
                }
            }}}},
            "responses": {
                "201": {"description": "The stream with its publish path, user, key and address. The key is shown only here."},
                "409": {"description": "The hub already holds the most streams it accepts."},
                "422": {"description": "Invalid name, team or map object."},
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
