//! Lets a phone watch a stream, or send one.
//!
//! To watch, the hub passes the phone's WebRTC offer to `MediaMTX` and sends the
//! answer back over LXMF. The video then goes straight from `MediaMTX` to the
//! phone, which never gets an address or a key. To send, a phone of a team asks,
//! and gets the address and key of a stream of its own, unless an operator
//! revoked that.
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use r3akt_profile_rch::MissionCommandEnvelope;
use r3akt_rch_core::{RchCommandTransaction, RchCoreError, VideoPhone, VideoStreamRow};
use r3akt_video::mediamtx::PlayError;
use serde_json::{Value, json};
use tokio::sync::mpsc::{Receiver, Sender, channel};

use super::routes::{MAX_STREAMS, NewStream, new_row, own_publish_url};
use super::worker::record_change;
use super::{Video, announce, fixed_hex, unix_now};
use crate::durable_broker::answer::{Response, completed, rejected};
use crate::durable_broker::queue_with_change;
use crate::rem_team_routing::mission_response_fields;
use crate::{
    ApiError, AppState, DeliveryMode, OutboundMessageRecord, record_system_event_best_effort,
    unix_now_ms,
};

const MAX_WAITING: usize = 16;
/// A phone does not wait longer, and its offer grows stale.
const MAX_WAIT: Duration = Duration::from_secs(30);

/// Enough for a team that sends from every device, and little enough that a
/// mistake can't use up the hub's bandwidth.
const MAX_FROM_PHONES: usize = 9;
/// How long the hub keeps a phone's stream while nothing arrives. A phone that
/// loses its network can go on with the same address meanwhile.
const KEEP_SECONDS: u64 = 10 * 60;

pub(crate) enum Asked {
    /// Checked already: the phone may watch the stream.
    Play {
        stream_id: [u8; 8],
        offer: String,
    },
    Publish,
    Unpublish,
}

pub(crate) struct PhoneRequest {
    /// The LXMF address of the phone.
    pub destination: String,
    pub asked: Asked,
    pub command: MissionCommandEnvelope,
    pub team_uid: Option<String>,
    pub at: Instant,
}

pub(super) struct PhoneQueue {
    sender: Sender<PhoneRequest>,
    /// None once the worker has it.
    receiver: Mutex<Option<Receiver<PhoneRequest>>>,
}

impl Default for PhoneQueue {
    fn default() -> Self {
        let (sender, receiver) = channel(MAX_WAITING);
        Self {
            sender,
            receiver: Mutex::new(Some(receiver)),
        }
    }
}

impl PhoneQueue {
    pub(super) fn take(&self) -> Option<Receiver<PhoneRequest>> {
        self.receiver
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
    }

    #[cfg(test)]
    pub(super) fn take_for_test(&self) -> Receiver<PhoneRequest> {
        self.take().expect("no worker runs in a test")
    }

    #[cfg(test)]
    pub(super) fn give_back(&self, receiver: Receiver<PhoneRequest>) {
        *self.receiver.lock().expect("receiver") = Some(receiver);
    }
}

impl Video {
    pub(crate) fn is_off(&self) -> bool {
        self.service().is_none()
    }

    /// False when too many phones wait already.
    pub(crate) fn ask(&self, request: PhoneRequest) -> bool {
        self.phones.sender.try_send(request).is_ok()
    }
}

/// Answers one phone after the other. A hub that stops here has not answered,
/// and the phone asks again.
pub(super) async fn answer_phones(state: AppState) {
    let Some(mut requests) = state.video.phones.take() else {
        return;
    };
    loop {
        let mut request = None;
        let next = async { request = requests.recv().await };
        if !state.runtime_exit.until(next).await {
            return;
        }
        let Some(request) = request else {
            return;
        };
        let state = state.clone();
        let answered = tokio::task::spawn_blocking(move || answer(&state, &request)).await;
        match answered {
            Ok(Ok(())) => {}
            Ok(Err(error)) => eprintln!("video answer to a phone failed: {error}"),
            Err(error) => eprintln!("video answer to a phone failed: {error}"),
        }
    }
}

pub(super) fn answer(state: &AppState, request: &PhoneRequest) -> Result<(), ApiError> {
    if request.at.elapsed() > MAX_WAIT {
        return Ok(());
    }
    let response = match &request.asked {
        Asked::Play { stream_id, offer } => play(state, request, *stream_id, offer),
        Asked::Unpublish => unpublish(state, request)?,
        // The stream and its answer are saved together: a phone that gets no
        // address can't use one.
        Asked::Publish => {
            queue_with_change(state, |unit| {
                let response = publish(state, unit, request)?;
                Ok(((), vec![message(request, response)?]))
            })?;
            state.video.changed.notify_one();
            return Ok(());
        }
    };
    let message = message(request, response)?;
    queue_with_change(state, |_| Ok(((), vec![message])))
}

fn message(request: &PhoneRequest, response: Response) -> Result<OutboundMessageRecord, ApiError> {
    let fields = mission_response_fields(&response, request.team_uid.as_deref())?;
    Ok(OutboundMessageRecord {
        message_id: uuid::Uuid::new_v4().to_string(),
        topic_id: None,
        destination: Some(request.destination.clone()),
        sender: "northbound".into(),
        content: response.content,
        delivery_mode: DeliveryMode::Targeted,
        delivery_method: "auto".into(),
        delivery_policy_reason: "sdk_owned".into(),
        delivery_state: "queued".into(),
        delivery_metadata: json!({"lxmf_fields": fields}),
        created_ts_ms: unix_now_ms(),
        attachments: Vec::new(),
    })
}

fn play(state: &AppState, request: &PhoneRequest, stream_id: [u8; 8], offer: &str) -> Response {
    let refuse = |code: &str, reason: &str| rejected(&request.command, code, reason);
    let Some(player) = state
        .video
        .service()
        .and_then(|service| service.player.clone())
    else {
        return refuse("playback_off", "videos can't be watched through this hub");
    };
    match player.play(stream_id, offer) {
        Ok(playback) => completed(
            &request.command,
            json!({
                "status": "ok",
                "stream_id": hex::encode(stream_id),
                "answer": playback.answer,
            }),
        ),
        Err(PlayError::NotLive) => refuse("not_live", "the video has ended"),
        Err(PlayError::Unplayable(reason)) => refuse("unplayable", &reason),
        Err(PlayError::Server(error)) => {
            eprintln!("video answer to a phone: {error}");
            refuse("video_unavailable", "the video server does not work")
        }
    }
}

fn storage(error: RchCoreError) -> ApiError {
    ApiError::Internal(error.to_string())
}

/// Gives the phone a stream of its own, one for each kind of device. While one
/// is live, the phone gets the same one again: its first answer can be lost.
fn publish(
    state: &AppState,
    unit: &RchCommandTransaction<'_>,
    request: &PhoneRequest,
) -> Result<Response, ApiError> {
    let refuse = |code: &str, reason: &str| Ok(rejected(&request.command, code, reason));
    let Some(video) = state.video.service() else {
        return refuse("video_off", "this hub has no video server");
    };
    if video.publish_address.is_none() {
        return refuse("publish_off", "this hub has no address for sending videos");
    }
    let text = |name: &str| {
        let value = request.command.args.get(name).and_then(Value::as_str);
        value.map(str::to_owned)
    };
    let team_uid = text("team_uid").or_else(|| request.team_uid.clone());
    let publisher = match &team_uid {
        Some(team_uid) => unit
            .video_publisher(&request.destination, team_uid)
            .map_err(storage)?,
        None => None,
    };
    let (Some(team_uid), Some(publisher)) = (team_uid, publisher) else {
        return refuse("not_in_team", "team_uid must be a team of this phone");
    };
    if !publisher.allowed {
        return refuse("unauthorized", "an operator revoked video for this client");
    }
    let asked = NewStream {
        name: text("name").unwrap_or_default(),
        team_uid,
        object_id: text("object_id"),
        device: Some(text("device").unwrap_or_else(|| "camera".to_owned())),
        operator_uid: Some(publisher.member_uid),
    };
    let mut row = match new_row(asked) {
        Ok(row) => row,
        Err(ApiError::Unprocessable(reason)) => return refuse("invalid_payload", &reason),
        Err(error) => return Err(error),
    };
    let keep_until = row.created_at + KEEP_SECONDS;
    row.phone = Some(VideoPhone {
        destination: request.destination.clone(),
        keep_until,
    });
    let streams = unit.video_streams().map_err(storage)?;
    let own = streams
        .iter()
        .find(|stream| is_from(stream, &request.destination) && stream.device == row.device);
    match own {
        // Otherwise asking again would undo what the operator did.
        Some(own) if own.stopped => return refuse("stopped", "an operator stopped this video"),
        Some(own) if own.tracker.live.is_some() => {
            unit.keep_video_stream(&own.stream_id, keep_until)
                .map_err(storage)?;
            row = own.clone();
        }
        _ => {
            if let Some(own) = own {
                unit.delete_video_stream(&own.stream_id).map_err(storage)?;
            }
            let others = streams.iter().filter(|stream| stream.phone.is_some());
            if others.count() - usize::from(own.is_some()) >= MAX_FROM_PHONES
                || !unit
                    .insert_video_stream(&row, MAX_STREAMS)
                    .map_err(storage)?
            {
                return refuse("full", "the hub takes no more videos now");
            }
        }
    }
    Ok(completed(
        &request.command,
        json!({
            "status": "ok",
            "stream_id": hex::encode(row.stream_id),
            "url": own_publish_url(&video, &row),
            "keep_minutes": KEEP_SECONDS / 60,
        }),
    ))
}

fn is_from(stream: &VideoStreamRow, destination: &str) -> bool {
    let phone = stream.phone.as_ref();
    phone.is_some_and(|phone| phone.destination == destination)
}

/// Ends a stream of the phone's own, and withdraws its key.
fn unpublish(state: &AppState, request: &PhoneRequest) -> Result<Response, ApiError> {
    let stream_id = request.command.args.get("stream_id");
    let stream_id: Option<[u8; 8]> = stream_id.and_then(Value::as_str).and_then(fixed_hex);
    let closed = match stream_id {
        Some(stream_id) => announce::remove_if(state, stream_id, |stream| {
            // A stopped one stays, so that the phone can't start it anew.
            is_from(stream, &request.destination) && !stream.stopped
        })?,
        None => None,
    };
    let Some(closed) = closed else {
        return Ok(rejected(
            &request.command,
            "not_found",
            "this phone sends no such video",
        ));
    };
    finish(state, &closed);
    Ok(completed(&request.command, json!({"status": "ok"})))
}

fn finish(state: &AppState, closed: &announce::Closed) {
    if let Some((end, recipients)) = &closed.end {
        record_change(state, &closed.stream, end, *recipients);
    }
    state.video.changed.notify_one();
}

/// Closes the streams of phones that lost the right or left the team, and those
/// that nobody used for a while.
pub(super) fn follow_phones(state: &AppState) -> Result<(), String> {
    let text = |error: RchCoreError| format!("read phone streams: {error}");
    let path = state
        .sqlite_path
        .as_deref()
        .ok_or("video needs the RCH database")?;
    let store = state.store_pool.read(path).map_err(text)?;
    let now = unix_now().map_err(|error| error.to_string())?;
    for stream in store.video_streams().map_err(text)? {
        let Some(phone) = &stream.phone else {
            continue;
        };
        let publisher = store
            .video_publisher(&phone.destination, &stream.team_uid)
            .map_err(text)?;
        let allowed = publisher.is_some_and(|publisher| publisher.allowed);
        let in_use = stream.stopped || stream.tracker.live.is_some();
        let result = if !allowed || (!in_use && phone.keep_until <= now) {
            close(state, &stream, allowed)
        } else if in_use && phone.keep_until < now + KEEP_SECONDS / 2 {
            queue_with_change(state, |unit| {
                unit.keep_video_stream(&stream.stream_id, now + KEEP_SECONDS)
                    .map_err(storage)?;
                Ok(((), Vec::new()))
            })
        } else {
            Ok(())
        };
        result.map_err(|error| format!("follow phone streams: {error}"))?;
    }
    Ok(())
}

fn close(state: &AppState, stream: &VideoStreamRow, allowed: bool) -> Result<(), ApiError> {
    let phone = &stream.phone;
    // Not if the phone asked again since the look.
    let closed = announce::remove_if(state, stream.stream_id, |now| {
        !allowed || (now.phone == *phone && now.tracker.live.is_none() && !now.stopped)
    })?;
    let Some(closed) = closed else {
        return Ok(());
    };
    if !allowed {
        record_system_event_best_effort(
            state,
            "video_right_withdrawn",
            "Video closed: its phone may not send videos any more",
            json!({"stream_id": hex::encode(stream.stream_id), "name": stream.name}),
        );
    }
    finish(state, &closed);
    Ok(())
}
