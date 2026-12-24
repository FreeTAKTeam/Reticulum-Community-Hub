//! Keeps the media server in step with the registered streams, and records
//! when one starts or ends. The only code that calls the media server.
use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;

use r3akt_rch_core::{RchSqliteStore, VideoStreamRow};
use r3akt_video::{MediaState, VideoAnnouncement};
use serde_json::json;

use super::{ServerStatus, VideoService, unix_now};
use crate::{
    AppState, record_system_event_best_effort, runtime_shutdown_requested,
    with_required_core_store_write,
};

const POLL_INTERVAL: Duration = Duration::from_secs(3);

/// Runs until the process exits; returns at once when video is off.
pub fn spawn_video_worker(state: AppState) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let Some(video) = state.video.clone() else {
            return;
        };
        loop {
            if !runtime_shutdown_requested(&state) {
                let (pass_state, pass_video) = (state.clone(), Arc::clone(&video));
                let pass = tokio::task::spawn_blocking(move || run_pass(&pass_state, &pass_video));
                if let Err(error) = pass.await {
                    eprintln!("video worker pass failed: {error}");
                }
            }
            let next = async {
                tokio::select! {
                    () = video.changed.notified() => {}
                    () = tokio::time::sleep(POLL_INTERVAL) => {}
                }
            };
            if !state.runtime_exit.until(next).await {
                break;
            }
        }
    })
}

/// One comparison of the hub's list with the media server.
pub(super) fn run_pass(state: &AppState, video: &VideoService) {
    let result = registered_streams(state).and_then(|streams| {
        let wanted = streams.iter().map(|stream| stream.stream_id).collect();
        let readable = video
            .client
            .sync(&wanted)
            .map_err(|error| error.to_string());
        let saved = follow_streams(state, &streams, readable.as_ref().ok());
        readable.map(|_| ()).and(saved)
    });
    report(state, video, result.err());
}

fn registered_streams(state: &AppState) -> Result<Vec<VideoStreamRow>, String> {
    let path = state
        .sqlite_path
        .as_deref()
        .ok_or("video needs the RCH database")?;
    RchSqliteStore::open_read_only(path)
        .and_then(|store| store.video_streams())
        .map_err(|error| format!("read streams: {error}"))
}

/// `readable` is None when the media server did not answer.
fn follow_streams(
    state: &AppState,
    streams: &[VideoStreamRow],
    readable: Option<&BTreeSet<[u8; 8]>>,
) -> Result<(), String> {
    let now = unix_now().map_err(|error| error.to_string())?;
    for stream in streams {
        let seen = match readable {
            None => MediaState::Unknown,
            Some(live) if live.contains(&stream.stream_id) => MediaState::Readable,
            Some(_) => MediaState::Absent,
        };
        let mut tracker = stream.tracker;
        let announcement = tracker
            .observe(&stream.details(), seen, now)
            .map_err(|error| format!("{}: {error}", hex::encode(stream.stream_id)))?;
        if tracker == stream.tracker {
            continue;
        }
        let saved = with_required_core_store_write(state, |store| {
            store.save_video_stream_state(&stream.stream_id, &stream.tracker, &tracker)
        })
        .map_err(|error| format!("save stream state: {error}"))?;
        if let Some(announcement) = announcement.filter(|_| saved) {
            record_change(state, stream, &announcement);
        }
    }
    Ok(())
}

/// The event log shows the change. Telling the team over LXMF comes with #341's next part.
pub(super) fn record_change(
    state: &AppState,
    stream: &VideoStreamRow,
    announcement: &VideoAnnouncement,
) {
    let (event, message, revision) = match announcement {
        VideoAnnouncement::Start(start) => (
            "video_stream_started",
            "Video stream started",
            start.revision,
        ),
        VideoAnnouncement::End(end) => ("video_stream_ended", "Video stream ended", end.revision),
    };
    record_system_event_best_effort(
        state,
        event,
        message,
        json!({
            "stream_id": hex::encode(stream.stream_id),
            "name": stream.name,
            "team_uid": stream.team_uid,
            "revision": revision,
        }),
    );
}

/// Shows the last result to the operator, and logs only a change.
fn report(state: &AppState, video: &VideoService, error: Option<String>) {
    let next = ServerStatus {
        reachable: Some(error.is_none()),
        checked_at: unix_now().ok(),
        error,
    };
    let previous = match video.status.write() {
        Ok(mut status) => std::mem::replace(&mut *status, next.clone()),
        Err(error) => {
            eprintln!("video status: {error}");
            return;
        }
    };
    if previous.reachable == next.reachable {
        return;
    }
    let (event, message) = if next.error.is_none() {
        ("video_server_ready", "Video server is ready")
    } else {
        ("video_server_error", "Video server can't be used")
    };
    record_system_event_best_effort(state, event, message, json!({"error": next.error}));
}
