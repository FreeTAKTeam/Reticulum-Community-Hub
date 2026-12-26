//! Who gets a picture marker over LXMF: the team that the picture is for, as
//! for the picture itself (#345). Its metadata tells where the camera was.
//! Every other marker is for everyone who may read markers.
use super::{ApiError, RchCommandTransaction, Value, storage};
use r3akt_profile_rch::MissionCommandEnvelope;
use r3akt_rch_core::{MarkerPictureRow, MissionSyncResponse};
use std::collections::{HashMap, HashSet};

fn requested_team(mission: &MissionCommandEnvelope) -> Option<&str> {
    mission.args.get("_rem_team_uid").and_then(Value::as_str)
}

/// Runs a mission command without the picture markers that are not for its
/// sender. A list leaves them out, and a change to one is answered as for a
/// marker that does not exist.
pub(super) fn handle(
    unit: &mut RchCommandTransaction<'_>,
    mission: &MissionCommandEnvelope,
) -> Result<Vec<MissionSyncResponse>, ApiError> {
    let hidden = hidden_markers(unit, mission)?;
    let core = unit.core_mut();
    let aside = core.set_markers_aside(&hidden);
    let responses = core.handle_mission_sync_command(mission);
    core.return_markers(aside);
    Ok(responses)
}

fn hidden_markers(
    unit: &mut RchCommandTransaction<'_>,
    mission: &MissionCommandEnvelope,
) -> Result<HashSet<String>, ApiError> {
    let list = match mission.command_type.as_str() {
        "mission.marker.list" => true,
        "mission.marker.patch" | "mission.marker.position.patch" | "mission.marker.delete" => false,
        _ => return Ok(HashSet::new()),
    };
    let mut markers = unit.core_mut().markers();
    markers.retain(|marker| marker.picture.is_some());
    if markers.is_empty() {
        return Ok(HashSet::new());
    }
    let sender = mission.source.rns_identity.as_str();
    let mut sender_teams = unit.teams_of(sender).map_err(storage)?;
    if list && let Some(team) = requested_team(mission) {
        // This list is also relayed to that team, so it holds no other team's pictures.
        sender_teams.retain(|mine| mine == team);
    }
    // Pictures of one team, or of one writer without a team, share an answer.
    let mut answers: HashMap<(Option<String>, Option<String>), bool> = HashMap::new();
    let mut hidden = HashSet::new();
    for marker in markers {
        let picture = unit.picture_of_marker(&marker).map_err(storage)?;
        // Whoever made a marker may still change it after leaving the team.
        if !list && picture.writer_id.as_deref() == Some(sender) {
            continue;
        }
        let key = match &picture.team_uid {
            Some(team) => (Some(team.clone()), None),
            None => (None, picture.writer_id.clone()),
        };
        let shared = if let Some(answer) = answers.get(&key) {
            *answer
        } else {
            let answer = shares_team(unit, &picture, &sender_teams)?;
            answers.insert(key, answer);
            answer
        };
        if !shared {
            hidden.insert(marker.object_destination_hash);
        }
    }
    Ok(hidden)
}

fn shares_team(
    unit: &mut RchCommandTransaction<'_>,
    picture: &MarkerPictureRow,
    teams: &HashSet<String>,
) -> Result<bool, ApiError> {
    let picture_teams = unit.picture_teams(picture).map_err(storage)?;
    Ok(!picture_teams.is_disjoint(teams))
}

/// The team that a command's event is relayed to: the one the sender asked
/// for, except that a picture marker's event goes to the picture's team. The
/// sender may be in both and working in the other one.
pub(super) fn relay_team(
    unit: &mut RchCommandTransaction<'_>,
    mission: &MissionCommandEnvelope,
    responses: &[MissionSyncResponse],
) -> Result<Option<String>, ApiError> {
    let Some(team) = requested_team(mission) else {
        return Ok(None);
    };
    let picture = responses
        .iter()
        .filter_map(MissionSyncResponse::event_field)
        .filter_map(|event| event.get("payload"))
        .filter(|payload| payload.get("picture").is_some_and(Value::is_object))
        .find_map(|payload| {
            let marker_id = payload.get("object_destination_hash")?.as_str()?;
            let message_id = payload
                .pointer("/picture/message_id")
                .and_then(Value::as_str);
            Some((marker_id, message_id))
        });
    let Some((marker_id, message_id)) = picture else {
        return Ok(Some(team.to_string()));
    };
    let picture = unit.picture_of(marker_id, message_id).map_err(storage)?;
    let picture_teams = unit.picture_teams(&picture).map_err(storage)?;
    if picture_teams.contains(team) {
        return Ok(Some(team.to_string()));
    }
    let sender_teams = unit
        .teams_of(&mission.source.rns_identity)
        .map_err(storage)?;
    Ok(picture_teams.intersection(&sender_teams).min().cloned())
}

/// Whether the telemetry collector has to leave out a sensor origin, because
/// its marker is a picture marker that is not for `reader`.
pub(super) fn hidden_origin(
    unit: &mut RchCommandTransaction<'_>,
    reader: &str,
    origin_id: &str,
) -> Result<bool, ApiError> {
    let Some(marker) = unit
        .sensor_parent_marker(origin_id)
        .map_err(storage)?
        .filter(|marker| marker.picture.is_some())
    else {
        return Ok(false);
    };
    let picture = unit.picture_of_marker(&marker).map_err(storage)?;
    let teams = unit.teams_of(reader).map_err(storage)?;
    Ok(!shares_team(unit, &picture, &teams)?)
}
