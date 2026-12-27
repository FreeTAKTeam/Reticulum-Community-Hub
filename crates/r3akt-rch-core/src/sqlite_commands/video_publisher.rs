//! Who may start a video from a phone.
use std::collections::{HashMap, HashSet};

use super::super::{
    Connection, RchCore, SubjectOperationRight, VIDEO_PUBLISH_OPERATION, decode_msgpack,
    sqlite_command_reads::ReadSet,
};
use super::{RchCommandTransaction, RchCoreError, RchSqliteStore};

/// A phone of a team, as the member that an operator knows.
#[derive(Debug, PartialEq, Eq)]
pub struct VideoPublisher {
    pub member_uid: String,
    /// False once an operator revoked [`VIDEO_PUBLISH_OPERATION`].
    pub allowed: bool,
}

impl RchSqliteStore {
    /// None when no phone of the team has this destination, or it is banned.
    pub fn video_publisher(
        &self,
        destination: &str,
        team_uid: &str,
    ) -> Result<Option<VideoPublisher>, RchCoreError> {
        publisher(&self.connection, destination, team_uid)
    }
}

impl RchCommandTransaction<'_> {
    /// As [`RchSqliteStore::video_publisher`].
    pub fn video_publisher(
        &self,
        destination: &str,
        team_uid: &str,
    ) -> Result<Option<VideoPublisher>, RchCoreError> {
        publisher(&self.transaction, destination, team_uid)
    }
}

/// Reads the current rows, so a right or a membership that was withdrawn a
/// moment ago no longer counts. Being in the team is enough: only a denial, for
/// the member or for this one client, keeps a phone out.
fn publisher(
    connection: &Connection,
    destination: &str,
    team_uid: &str,
) -> Result<Option<VideoPublisher>, RchCoreError> {
    let mut read = ReadSet::new(connection);
    read.recipients(None, Some(team_uid))?;
    let member = member(
        &RchCore::from_snapshot(read.snapshot)?,
        destination,
        team_uid,
    );
    let Some((member_uid, identity)) = member else {
        return Ok(None);
    };
    let mut statement = connection.prepare_cached(
        "SELECT payload FROM rch_subject_operation_rights WHERE operation=?1 AND scope_type='global' AND ((subject_type='team_member' AND subject_id=?2) OR (subject_type='identity' AND subject_id IN (?3,?4)))",
    )?;
    let rights = statement
        .query_map(
            [VIDEO_PUBLISH_OPERATION, &member_uid, &identity, destination],
            |row| row.get::<_, Vec<u8>>(0),
        )?
        .map(|payload| Ok(decode_msgpack::<SubjectOperationRight>(&payload?)?.granted))
        .collect::<Result<Vec<_>, RchCoreError>>()?;
    Ok(Some(VideoPublisher {
        member_uid,
        allowed: rights.into_iter().all(|granted| granted),
    }))
}

/// The UID and identity of the member whose REM phone has this destination.
fn member(core: &RchCore, destination: &str, team_uid: &str) -> Option<(String, String)> {
    let teams = HashSet::from([team_uid.to_string()]);
    core.durable_team_directory_members(&teams, None, None, &HashMap::new(), 0)
        .into_iter()
        .find(|member| member["destination_hash"] == destination)
        .and_then(|member| {
            let text = |name: &str| member[name].as_str().map(str::to_string);
            Some((text("team_member_uid")?, text("identity")?))
        })
}
