//! The answer to a command that the hub handles itself.
use super::{Value, json};
use r3akt_profile_rch::{CommandResultEnvelope, CommandResultStatus, MissionCommandEnvelope};

pub(crate) type Response = r3akt_rch_core::MissionSyncResponse;

fn result(
    mission: &MissionCommandEnvelope,
    status: CommandResultStatus,
    code: Option<&str>,
    reason: Option<&str>,
    value: Value,
) -> Response {
    Response::results(CommandResultEnvelope {
        command_id: mission.command_id.clone(),
        status,
        detail: None,
        reason_code: code.map(str::to_string),
        reason: reason.map(str::to_string),
        required_capabilities: vec![],
        accepted_at: None,
        by_identity: None,
        correlation_id: mission.correlation_id.clone(),
        result: value,
    })
}

pub(crate) fn rejected(mission: &MissionCommandEnvelope, code: &str, reason: &str) -> Response {
    result(
        mission,
        CommandResultStatus::Rejected,
        Some(code),
        Some(reason),
        json!({"status": "rejected"}),
    )
}

pub(crate) fn completed(mission: &MissionCommandEnvelope, value: Value) -> Response {
    result(mission, CommandResultStatus::Completed, None, None, value)
}
