//! Lets the operator's web page watch a stream. RCH passes the page's WebRTC
//! offer to `MediaMTX` and its answer back; the video then goes straight from
//! `MediaMTX` to the page. The page never gets an address or a key.
use std::sync::Arc;

use axum::extract::{DefaultBodyLimit, Path, State};
use axum::http::StatusCode;
use axum::routing::{delete, post};
use axum::{Json, Router};
use r3akt_video::mediamtx::{MAX_SDP_BYTES, MediaMtxPlayer, PlayError};
use serde::Deserialize;
use serde_json::{Value, json};

use super::fixed_hex;
use crate::sqlite_read_helpers::run_sqlite_read_blocking;
use crate::{ApiError, AppState};

pub(crate) fn playback_routes() -> Router<AppState> {
    Router::new()
        .route("/Video/Streams/{stream_id}/Playback", post(play))
        .route(
            "/Video/Streams/{stream_id}/Playback/{session}",
            delete(stop),
        )
        // JSON escapes each line end of the offer.
        .layer(DefaultBodyLimit::max(2 * MAX_SDP_BYTES))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Offer {
    offer: String,
}

async fn play(
    State(state): State<AppState>,
    Path(stream_id): Path<String>,
    Json(input): Json<Offer>,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    let player = player(&state)?;
    let stream_id = parse(&stream_id)?;
    let known = run_sqlite_read_blocking(&state, "video needs the RCH database", move |store| {
        store
            .video_stream(&stream_id)
            .map_err(|error| ApiError::Internal(error.to_string()))
    })
    .await?;
    if known.is_none() {
        return Err(unknown());
    }
    let playback = tokio::task::spawn_blocking(move || player.play(stream_id, &input.offer))
        .await
        .map_err(|error| ApiError::Internal(error.to_string()))?
        .map_err(|error| match &error {
            PlayError::NotLive => ApiError::Conflict(error.to_string()),
            PlayError::Unplayable(_) => ApiError::Unprocessable(error.to_string()),
            PlayError::Server(_) => ApiError::ServiceUnavailable(error.to_string()),
        })?;
    Ok((
        StatusCode::CREATED,
        Json(json!({"session": playback.session, "answer": playback.answer})),
    ))
}

/// Works for a stream that was removed meanwhile, too.
async fn stop(
    State(state): State<AppState>,
    Path((stream_id, session)): Path<(String, String)>,
) -> Result<StatusCode, ApiError> {
    let player = player(&state)?;
    let stream_id = parse(&stream_id)?;
    tokio::task::spawn_blocking(move || player.stop(stream_id, &session))
        .await
        .map_err(|error| ApiError::Internal(error.to_string()))?
        .map_err(|error| ApiError::ServiceUnavailable(error.to_string()))?;
    Ok(StatusCode::NO_CONTENT)
}

fn player(state: &AppState) -> Result<Arc<MediaMtxPlayer>, ApiError> {
    state.video()?.player.clone().ok_or_else(|| {
        ApiError::ServiceUnavailable(
            "Playback is off. Set RCH_VIDEO_WEBRTC_URL to the MediaMTX WebRTC address.".into(),
        )
    })
}

fn parse(stream_id: &str) -> Result<[u8; 8], ApiError> {
    fixed_hex(stream_id).ok_or_else(unknown)
}

fn unknown() -> ApiError {
    ApiError::NotFound("video stream not found".into())
}

pub(crate) fn openapi_play() -> Value {
    json!({
        "post": {
            "summary": "Watch a live stream: exchange a WebRTC offer for the video server's answer.",
            "parameters": [crate::openapi_path_parameter("stream_id")],
            "requestBody": {"required": true, "content": {"application/json": {"schema": {
                "type": "object",
                "additionalProperties": false,
                "required": ["offer"],
                "properties": {
                    "offer": {"type": "string", "description": "The SDP offer with all of its ICE candidates"}
                }
            }}}},
            "responses": {
                "201": {"description": "The SDP answer, and the session that ends this playback."},
                "404": {"description": "No such stream."},
                "409": {"description": "Nobody is sending this stream now."},
                "422": {"description": "The video server can't play this stream to this viewer, for example because of its codec."},
                "503": {"description": "Playback is not configured, or the video server does not work."}
            }
        }
    })
}

pub(crate) fn openapi_stop() -> Value {
    json!({
        "delete": {
            "summary": "End a playback. It also ends by itself when the viewer is gone.",
            "parameters": [
                crate::openapi_path_parameter("stream_id"),
                crate::openapi_path_parameter("session")
            ],
            "responses": {
                "204": {"description": "Ended, or already over."},
                "503": {"description": "Playback is not configured, or the video server does not work."}
            }
        }
    })
}
