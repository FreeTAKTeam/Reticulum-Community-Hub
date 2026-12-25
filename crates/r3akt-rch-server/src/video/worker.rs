//! Keeps the media server in step with the registered streams, and records
//! when one starts or ends. The only code that calls the media server.
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use r3akt_rch_core::{RchSqliteStore, VideoStreamRow};
use r3akt_video::mediamtx::StreamFacts;
use r3akt_video::{MediaState, VideoAnnouncement};
use serde_json::json;

use super::announce::save_observation;
use super::{ServerStatus, VideoService, explain, unix_now};
use crate::{AppState, record_system_event_best_effort, runtime_shutdown_requested};

const POLL_INTERVAL: Duration = Duration::from_secs(3);
/// A shorter time between two looks gives no useful bitrate.
const SHORTEST_MEASURE: Duration = Duration::from_secs(2);

/// Follows the media server and answers the phones that watch or send. Runs
/// until the process exits, and rests while video is off.
pub fn spawn_video_worker(state: AppState) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let phones = super::phone::answer_phones(state.clone());
        tokio::join!(follow_server(state), phones);
    })
}

async fn follow_server(state: AppState) {
    loop {
        if let Some(video) = state.video.service()
            && !runtime_shutdown_requested(&state)
        {
            let pass_state = state.clone();
            let pass = tokio::task::spawn_blocking(move || run_pass(&pass_state, &video));
            if let Err(error) = pass.await {
                eprintln!("video worker pass failed: {error}");
            }
        }
        let next = async {
            tokio::select! {
                () = state.video.changed.notified() => {}
                () = tokio::time::sleep(POLL_INTERVAL) => {}
            }
        };
        if !state.runtime_exit.until(next).await {
            break;
        }
    }
}

/// One comparison of the hub's list with the media server.
pub(super) fn run_pass(state: &AppState, video: &VideoService) {
    // Before the comparison, which then takes away their paths.
    if let Err(error) = super::phone::follow_phones(state) {
        eprintln!("{error}");
    }
    let result = registered_streams(state).and_then(|streams| {
        // Without its path a stream ends at once, and its device is refused.
        let wanted = streams
            .iter()
            .filter(|stream| !stream.stopped)
            .map(|stream| stream.stream_id)
            .collect();
        let readable = video.client.sync(&wanted).map_err(|error| explain(&error));
        video.measure(readable.as_ref().ok(), Instant::now());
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

/// The last look at a live stream.
pub(super) struct Seen {
    pub facts: StreamFacts,
    /// Bits per second, once two looks are far enough apart.
    pub bitrate: Option<u64>,
    bytes: u64,
    since: Instant,
}

impl VideoService {
    /// Remembers what the media server said; None when it did not answer.
    fn measure(&self, live: Option<&BTreeMap<[u8; 8], StreamFacts>>, now: Instant) {
        let mut seen = self
            .seen
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut before = std::mem::take(&mut *seen);
        for (stream_id, facts) in live.into_iter().flatten() {
            let look = look(before.remove(stream_id), facts, now);
            seen.insert(*stream_id, look);
        }
    }
}

fn look(before: Option<Seen>, facts: &StreamFacts, now: Instant) -> Seen {
    let fresh = |bitrate| Seen {
        facts: facts.clone(),
        bitrate,
        bytes: facts.received_bytes,
        since: now,
    };
    let Some(before) = before else {
        return fresh(None);
    };
    // Fewer bytes than before: the device connected again.
    let Some(received) = facts.received_bytes.checked_sub(before.bytes) else {
        return fresh(None);
    };
    let time = now.saturating_duration_since(before.since);
    if time < SHORTEST_MEASURE {
        return Seen {
            facts: facts.clone(),
            ..before
        };
    }
    let bits_per_second = u128::from(received) * 8_000 / time.as_millis();
    fresh(u64::try_from(bits_per_second).ok())
}

/// `readable` is None when the media server did not answer.
fn follow_streams(
    state: &AppState,
    streams: &[VideoStreamRow],
    readable: Option<&BTreeMap<[u8; 8], StreamFacts>>,
) -> Result<(), String> {
    let now = unix_now().map_err(|error| error.to_string())?;
    for stream in streams {
        let seen = match readable {
            None => MediaState::Unknown,
            Some(live) if live.contains_key(&stream.stream_id) => MediaState::Readable,
            Some(_) => MediaState::Absent,
        };
        let mut tracker = stream.tracker;
        let announcement = tracker
            .observe(&stream.details(), seen, now)
            .map_err(|error| format!("{}: {error}", hex::encode(stream.stream_id)))?;
        if tracker == stream.tracker {
            continue;
        }
        let recipients = save_observation(state, stream, &tracker, announcement.as_ref())
            .map_err(|error| format!("save stream state: {error}"))?;
        if let (Some(announcement), Some(recipients)) = (announcement, recipients) {
            record_change(state, stream, &announcement, recipients);
        }
    }
    Ok(())
}

/// Shows the change, and how many phones are told, in the event log.
pub(super) fn record_change(
    state: &AppState,
    stream: &VideoStreamRow,
    announcement: &VideoAnnouncement,
    recipients: usize,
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
            "recipients": recipients,
        }),
    );
}

/// Shows the last result to the operator, and logs only a change.
fn report(state: &AppState, video: &VideoService, error: Option<String>) {
    let mut next = ServerStatus {
        reachable: Some(error.is_none()),
        checked_at: unix_now().ok(),
        error,
        version: video.status().version,
    };
    // Asked again after each time that it was away, because it can be a new one.
    if next.error.is_none() && video.status().reachable != Some(true) {
        next.version = video.client.version().ok();
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    fn bitrate(before: Option<Seen>, received_bytes: u64, at: Instant) -> Seen {
        let facts = StreamFacts {
            received_bytes,
            ..StreamFacts::default()
        };
        look(before, &facts, at)
    }

    #[test]
    fn a_bitrate_needs_two_looks_that_are_not_too_close() {
        let start = Instant::now();
        let after = |millis| start + Duration::from_millis(millis);
        let first = bitrate(None, 1_000_000, start);
        assert_eq!(first.bitrate, None);
        let soon = bitrate(Some(first), 1_100_000, after(500));
        assert_eq!(soon.bitrate, None);
        // 750 kB in 3 seconds since the first look.
        let later = bitrate(Some(soon), 1_750_000, after(3_000));
        assert_eq!(later.bitrate, Some(2_000_000));
        let kept = bitrate(Some(later), 1_750_000, after(3_100));
        assert_eq!(kept.bitrate, Some(2_000_000));
        let again = bitrate(Some(kept), 5_000, after(6_000));
        assert_eq!(again.bitrate, None, "a new connection counts from zero");
    }
}
