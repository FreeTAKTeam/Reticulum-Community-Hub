//! Tells the stream's team over LXMF that a video started or ended.
//!
//! The new state and its messages are saved together, so a crash neither loses
//! an announcement nor repeats one. Delivery is the usual durable queue.
use std::collections::{BTreeSet, HashSet};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use r3akt_rch_core::{RchCommandTransaction, RchCoreError, RchSqliteStore, VideoStreamRow};
use r3akt_video::{StreamTracker, VideoAnnouncement, encode_video_announcement};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::durable_broker::queue_with_change;
use crate::{
    ApiError, AppState, DeliveryMode, OutboundMessageRecord, REM_COMMAND_PLACEHOLDER_BODY,
    normalize_identity_key, unix_now_ms,
};

/// Goes with each message, so that one that is still queued can be dropped.
#[derive(Serialize, Deserialize)]
struct Announced {
    stream_id: String,
    revision: u32,
    start: bool,
}

/// Saves an observation and queues what it announces. Returns the number of
/// recipients, or None when the stream was removed or changed meanwhile.
pub(super) fn save_observation(
    state: &AppState,
    stream: &VideoStreamRow,
    after: &StreamTracker,
    announcement: Option<&VideoAnnouncement>,
) -> Result<Option<usize>, ApiError> {
    let unwanted = unwanted_clients(state)?;
    queue_with_change(state, |unit| {
        if !unit
            .save_video_stream_state(&stream.stream_id, &stream.tracker, after)
            .map_err(internal)?
        {
            return Ok((None, Vec::new()));
        }
        let queued = match announcement {
            Some(announcement) => team_messages(state, unit, stream, announcement, &unwanted)?,
            None => Vec::new(),
        };
        Ok((Some(queued.len()), queued))
    })
}

/// A stream that was removed or stopped.
pub(super) struct Closed {
    pub stream: VideoStreamRow,
    /// The end of a stream that was live, and its number of recipients.
    pub end: Option<(VideoAnnouncement, usize)>,
}

/// Removes a stream, and queues its end if it was live. None when it is unknown.
pub(super) fn remove(state: &AppState, stream_id: [u8; 8]) -> Result<Option<Closed>, ApiError> {
    close(state, |unit| unit.delete_video_stream(&stream_id))
}

/// As [`remove`], for a stream that is still as the caller wants it.
pub(super) fn remove_if(
    state: &AppState,
    stream_id: [u8; 8],
    wanted: impl FnOnce(&VideoStreamRow) -> bool,
) -> Result<Option<Closed>, ApiError> {
    close(state, |unit| {
        if unit
            .video_stream(&stream_id)?
            .is_some_and(|stream| wanted(&stream))
        {
            unit.delete_video_stream(&stream_id)
        } else {
            Ok(None)
        }
    })
}

/// Stops a stream, and queues its end if it was live. None when it is unknown.
pub(super) fn stop(state: &AppState, stream_id: [u8; 8]) -> Result<Option<Closed>, ApiError> {
    close(state, |unit| {
        unit.set_video_stream_stopped(&stream_id, true)
    })
}

fn close(
    state: &AppState,
    change: impl FnOnce(&RchCommandTransaction<'_>) -> Result<Option<VideoStreamRow>, RchCoreError>,
) -> Result<Option<Closed>, ApiError> {
    let unwanted = unwanted_clients(state)?;
    queue_with_change(state, |unit| {
        let Some(mut stream) = change(unit).map_err(internal)? else {
            return Ok((None, Vec::new()));
        };
        if stream.tracker.live.is_none() {
            return Ok((Some(Closed { stream, end: None }), Vec::new()));
        }
        let before = stream.tracker;
        let end = stream
            .tracker
            .end(stream.stream_id)
            .map_err(|error| ApiError::Internal(error.to_string()))?;
        // Changes nothing for a stream that is gone.
        unit.save_video_stream_state(&stream.stream_id, &before, &stream.tracker)
            .map_err(internal)?;
        let queued = team_messages(state, unit, &stream, &end, &unwanted)?;
        let end = Some((end, queued.len()));
        Ok((Some(Closed { stream, end }), queued))
    })
}

/// Whether a queued message still says something true. A phone would ignore an
/// older revision anyway; this spares the radio link. Other messages pass.
pub(crate) fn still_current(
    store: &mut RchSqliteStore,
    destination: &str,
    metadata: &Value,
) -> Result<bool, ApiError> {
    let Some(announced) = metadata.get("video") else {
        return Ok(true);
    };
    let announced = Announced::deserialize(announced)
        .map_err(|error| ApiError::Internal(format!("queued video message: {error}")))?;
    let stream_id = super::fixed_hex(&announced.stream_id)
        .ok_or_else(|| ApiError::Internal("queued video message: stream ID".into()))?;
    let mut unit = store.begin_outbound_application().map_err(internal)?;
    let Some(stream) = unit.video_stream(&stream_id).map_err(internal)? else {
        // A removed stream still needs its end.
        return Ok(!announced.start);
    };
    Ok(stream.tracker.revision == announced.revision
        && (!announced.start || team(&mut unit, &stream)?.contains(destination)))
}

fn team_messages(
    state: &AppState,
    unit: &mut RchCommandTransaction<'_>,
    stream: &VideoStreamRow,
    announcement: &VideoAnnouncement,
    unwanted: &HashSet<String>,
) -> Result<Vec<OutboundMessageRecord>, ApiError> {
    let (start, revision) = match announcement {
        VideoAnnouncement::Start(start) => (true, start.revision),
        VideoAnnouncement::End(end) => (false, end.revision),
    };
    let fields = encode_video_announcement(announcement)
        .map_err(|error| ApiError::Internal(error.to_string()))?;
    let metadata = json!({
        "fanout_kind": "video_stream",
        "fanout_channel": "rem_video_event",
        "lxmf_fields": {"_lxmf_fields_msgpack_b64": STANDARD.encode(fields)},
        "video": Announced { stream_id: hex::encode(stream.stream_id), revision, start },
    });
    let allowlist = state.outbound_identity_allowlist.as_deref();
    Ok(team(unit, stream)?
        .into_iter()
        .filter(|member| !unwanted.contains(member))
        .filter(|member| allowlist.is_none_or(|allowed| allowed.contains(member)))
        .map(|member| OutboundMessageRecord {
            message_id: uuid::Uuid::new_v4().to_string(),
            topic_id: None,
            destination: Some(member),
            sender: "northbound".into(),
            content: REM_COMMAND_PLACEHOLDER_BODY.into(),
            delivery_mode: DeliveryMode::Targeted,
            delivery_method: "auto".into(),
            delivery_policy_reason: "sdk_owned".into(),
            delivery_state: "queued".into(),
            delivery_metadata: metadata.clone(),
            created_ts_ms: unix_now_ms(),
            attachments: Vec::new(),
        })
        .collect())
}

/// The REM phones of the stream's team, without banned ones.
pub(crate) fn team(
    unit: &mut RchCommandTransaction<'_>,
    stream: &VideoStreamRow,
) -> Result<BTreeSet<String>, ApiError> {
    unit.prepare_recipients(None, Some(&stream.team_uid))
        .map_err(internal)?;
    Ok(unit.core_mut().rem_team_destinations(&stream.team_uid))
}

/// Clients that paused the hub's messages or take text only, as for map markers.
fn unwanted_clients(state: &AppState) -> Result<HashSet<String>, ApiError> {
    Ok(state
        .clients
        .read()
        .map_err(|error| ApiError::Internal(error.to_string()))?
        .values()
        .filter(|client| client.paused || client.text_only)
        .filter_map(|client| normalize_identity_key(&client.identity))
        .collect())
}

fn internal(error: RchCoreError) -> ApiError {
    ApiError::Internal(error.to_string())
}
