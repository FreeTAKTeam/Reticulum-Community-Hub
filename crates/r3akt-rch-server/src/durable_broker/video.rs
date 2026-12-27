//! Video over LXMF: the `mission.video.*` commands, answered to the sender only.
//! A phone may see and watch the streams of its own teams, which are the ones
//! that the hub announces to it. It may send one unless an operator revoked that.
use std::collections::BTreeMap;
use std::time::Instant;

use r3akt_profile_rch::MissionCommandEnvelope;
use r3akt_rch_core::VideoStreamRow;
use r3akt_video::VIDEO_VALID_FOR_MINUTES;
use r3akt_video::mediamtx::MAX_SDP_BYTES;

use super::answer::{Response, completed, rejected};
use super::envelope::outgoing;
use super::{
    ApiError, InboxEvent, OutboundMessageRecord, ProtocolEnvelope, RchCommandTransaction, Value,
    json, normalize_identity_key, rem_team_routing, storage,
};
use crate::video::{Asked, PhoneRequest, Video, team};

/// More would cost too much time on a radio link. `total` tells of the rest.
const MAX_LISTED: usize = 8;

pub(super) fn handle(
    unit: &mut RchCommandTransaction<'_>,
    event: &InboxEvent,
    envelope: &ProtocolEnvelope,
    mission: &MissionCommandEnvelope,
    video: &Video,
    published: &mut Vec<OutboundMessageRecord>,
) -> Result<(), ApiError> {
    let sender = envelope.source.as_str();
    let response = if video.is_off() {
        Some(rejected(
            mission,
            "video_off",
            "this hub has no video server",
        ))
    } else {
        match mission.command_type.as_str() {
            "mission.video.list" => Some(list(unit, sender, mission)?),
            "mission.video.play" => play(unit, sender, mission, video)?,
            "mission.video.publish" => ask(sender, mission, video, Asked::Publish),
            "mission.video.unpublish" => ask(sender, mission, video, Asked::Unpublish),
            _ => Some(rejected(
                mission,
                "unknown_command",
                "Unsupported video command",
            )),
        }
    };
    let Some(response) = response else {
        return Ok(());
    };
    let fields = rem_team_routing::mission_response_fields(&response, asked_team(mission))?;
    let created = envelope.timestamp.timestamp_millis();
    published.push(outgoing(
        unit,
        event,
        sender,
        &response.content,
        fields,
        created,
    )?);
    Ok(())
}

fn asked_team(mission: &MissionCommandEnvelope) -> Option<&str> {
    mission.args.get("_rem_team_uid").and_then(Value::as_str)
}

/// The live streams of the sender's teams, newest first.
fn live_streams(
    unit: &mut RchCommandTransaction<'_>,
    sender: &str,
) -> Result<Vec<VideoStreamRow>, ApiError> {
    let Some(sender) = normalize_identity_key(sender) else {
        return Ok(Vec::new());
    };
    let mut teams: BTreeMap<String, bool> = BTreeMap::new();
    let mut own = Vec::new();
    for stream in unit.video_streams().map_err(storage)? {
        if stream.stopped || stream.tracker.live.is_none() {
            continue;
        }
        let member = if let Some(member) = teams.get(&stream.team_uid) {
            *member
        } else {
            let member = team(unit, &stream)?.contains(&sender);
            teams.insert(stream.team_uid.clone(), member);
            member
        };
        if member {
            own.push(stream);
        }
    }
    own.sort_by_key(|stream| {
        std::cmp::Reverse(stream.tracker.live.as_ref().map(|live| live.started_at))
    });
    Ok(own)
}

/// Says the same about each stream as the message that announces it.
fn list(
    unit: &mut RchCommandTransaction<'_>,
    sender: &str,
    mission: &MissionCommandEnvelope,
) -> Result<Response, ApiError> {
    let streams = live_streams(unit, sender)?;
    let items: Vec<Value> = streams
        .iter()
        .take(MAX_LISTED)
        .map(|stream| {
            let mut item = json!({
                "stream_id": hex::encode(stream.stream_id),
                "revision": stream.tracker.revision,
                "started_at": stream.tracker.live.as_ref().map(|live| live.started_at),
                "valid_for_minutes": VIDEO_VALID_FOR_MINUTES,
                "name": stream.name,
            });
            if let Some(object_id) = stream.object_id {
                item["object_id"] = json!(hex::encode(object_id));
            }
            item
        })
        .collect();
    Ok(completed(
        mission,
        json!({"status": "ok", "total": streams.len(), "items": items}),
    ))
}

/// Leaves the rest to the video worker, which answers the phone. Returns the
/// refusal when too many wait already. This transaction holds up every other
/// message, so it waits for no server.
fn ask(
    sender: &str,
    mission: &MissionCommandEnvelope,
    video: &Video,
    asked: Asked,
) -> Option<Response> {
    let queued = video.ask(PhoneRequest {
        destination: normalize_identity_key(sender).unwrap_or_else(|| sender.to_owned()),
        asked,
        command: mission.clone(),
        team_uid: asked_team(mission).map(str::to_owned),
        at: Instant::now(),
    });
    (!queued).then(|| rejected(mission, "busy", "too many phones ask at once, try again"))
}

/// Returns a refusal, or None when the answer follows.
fn play(
    unit: &mut RchCommandTransaction<'_>,
    sender: &str,
    mission: &MissionCommandEnvelope,
    video: &Video,
) -> Result<Option<Response>, ApiError> {
    let text = |name: &str| mission.args.get(name).and_then(Value::as_str);
    let Some(offer) =
        text("offer").filter(|offer| !offer.trim().is_empty() && offer.len() <= MAX_SDP_BYTES)
    else {
        return Ok(Some(rejected(
            mission,
            "invalid_payload",
            "offer must be a WebRTC offer",
        )));
    };
    // Another team's stream looks the same as one that does not exist.
    let stream = live_streams(unit, sender)?
        .into_iter()
        .find(|stream| Some(hex::encode(stream.stream_id).as_str()) == text("stream_id"));
    let Some(stream) = stream else {
        return Ok(Some(rejected(
            mission,
            "not_live",
            "no such live video in your teams",
        )));
    };
    let asked = Asked::Play {
        stream_id: stream.stream_id,
        offer: offer.to_owned(),
    };
    // The answer needs no second copy of the offer.
    let command = MissionCommandEnvelope {
        args: json!({"_rem_team_uid": asked_team(mission)}),
        ..mission.clone()
    };
    Ok(ask(sender, &command, video, asked))
}
