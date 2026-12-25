//! Registered R3V/1 streams, each with its publish key and last announced state.
use super::super::{
    Connection, RchCore, SubjectOperationRight, TeamMemberRecord, VIDEO_PUBLISH_OPERATION,
    decode_msgpack, sqlite_command_reads::ReadSet, sqlite_read_u64, sqlite_table_has_column,
    sqlite_u64,
};
use super::{RchCommandTransaction, RchCoreError, RchSqliteStore, params};
use r3akt_video::{LiveStream, StreamDetails, StreamTracker};
use rusqlite::{OptionalExtension, Row, TransactionBehavior};

pub(crate) fn initialize(connection: &Connection) -> Result<(), RchCoreError> {
    connection.execute_batch(
        "CREATE TABLE IF NOT EXISTS rch_video_streams(
            stream_id BLOB PRIMARY KEY,
            publish_key TEXT NOT NULL,
            name TEXT NOT NULL,
            team_uid TEXT NOT NULL,
            object_id BLOB,
            created_at INTEGER NOT NULL,
            revision INTEGER NOT NULL,
            started_at INTEGER,
            absent_since INTEGER,
            device TEXT,
            operator_uid TEXT,
            stopped INTEGER NOT NULL DEFAULT 0,
            phone TEXT,
            keep_until INTEGER);",
    )?;
    // Older databases lack these.
    for (column, kind) in [
        ("device", "TEXT"),
        ("operator_uid", "TEXT"),
        ("stopped", "INTEGER NOT NULL DEFAULT 0"),
        ("phone", "TEXT"),
        ("keep_until", "INTEGER"),
    ] {
        if !sqlite_table_has_column(connection, "rch_video_streams", column)? {
            connection.execute_batch(&format!(
                "ALTER TABLE rch_video_streams ADD COLUMN {column} {kind}"
            ))?;
        }
    }
    Ok(())
}

/// The phone that asked for a stream, and until when the hub keeps it for
/// that phone while nothing arrives.
#[derive(Clone, PartialEq, Eq)]
pub struct VideoPhone {
    pub destination: String,
    pub keep_until: u64,
}

/// A phone of a team, as the member that an operator knows.
#[derive(Debug, PartialEq, Eq)]
pub struct VideoPublisher {
    pub member_uid: String,
    /// Holds [`VIDEO_PUBLISH_OPERATION`].
    pub allowed: bool,
}

/// Times are Unix seconds.
#[derive(Clone, PartialEq, Eq)]
pub struct VideoStreamRow {
    pub stream_id: [u8; 8],
    pub publish_key: String,
    pub name: String,
    pub team_uid: String,
    pub object_id: Option<[u8; 16]>,
    /// What sends it, for example a drone. Shown on the video wall only.
    pub device: Option<String>,
    /// The team member who handles the device.
    pub operator_uid: Option<String>,
    /// The operator closed it: nobody may send it until it is started again.
    pub stopped: bool,
    /// None for a stream that an operator registered.
    pub phone: Option<VideoPhone>,
    pub created_at: u64,
    pub tracker: StreamTracker,
}

impl VideoStreamRow {
    #[must_use]
    pub fn details(&self) -> StreamDetails {
        StreamDetails {
            stream_id: self.stream_id,
            name: Some(self.name.clone()),
            object_id: self.object_id,
        }
    }
}

const COLUMNS: &str = "stream_id,publish_key,name,team_uid,object_id,created_at,revision,started_at,absent_since,device,operator_uid,stopped,phone,keep_until";

fn read_optional_u64(row: &Row<'_>, index: usize) -> rusqlite::Result<Option<u64>> {
    match row.get_ref(index)? {
        rusqlite::types::ValueRef::Null => Ok(None),
        _ => sqlite_read_u64(row, index).map(Some),
    }
}

fn read(row: &Row<'_>) -> rusqlite::Result<VideoStreamRow> {
    let absent_since = read_optional_u64(row, 8)?;
    let keep_until = read_optional_u64(row, 13)?;
    let phone: Option<String> = row.get(12)?;
    Ok(VideoStreamRow {
        stream_id: row.get(0)?,
        publish_key: row.get(1)?,
        name: row.get(2)?,
        team_uid: row.get(3)?,
        object_id: row.get(4)?,
        created_at: sqlite_read_u64(row, 5)?,
        device: row.get(9)?,
        operator_uid: row.get(10)?,
        stopped: row.get(11)?,
        phone: phone.map(|destination| VideoPhone {
            destination,
            keep_until: keep_until.unwrap_or(0),
        }),
        tracker: StreamTracker {
            revision: row.get(6)?,
            live: read_optional_u64(row, 7)?.map(|started_at| LiveStream {
                started_at,
                absent_since,
            }),
        },
    })
}

impl RchSqliteStore {
    /// Every registered stream, oldest first.
    pub fn video_streams(&self) -> Result<Vec<VideoStreamRow>, RchCoreError> {
        list(&self.connection)
    }

    pub fn video_stream(
        &self,
        stream_id: &[u8; 8],
    ) -> Result<Option<VideoStreamRow>, RchCoreError> {
        find(&self.connection, *stream_id)
    }

    /// Registers a stream; false when the hub already holds `limit` of them.
    pub fn insert_video_stream(
        &mut self,
        row: &VideoStreamRow,
        limit: usize,
    ) -> Result<bool, RchCoreError> {
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let inserted = insert(&transaction, row, limit)?;
        transaction.commit()?;
        Ok(inserted)
    }

    /// None when no phone of the team has this destination, or it is banned.
    pub fn video_publisher(
        &self,
        destination: &str,
        team_uid: &str,
    ) -> Result<Option<VideoPublisher>, RchCoreError> {
        publisher(&self.connection, destination, team_uid)
    }

    /// The name to show for a stream's operator; none for someone unknown.
    pub fn team_member_name(&self, uid: &str) -> Result<Option<String>, RchCoreError> {
        let payload: Option<Vec<u8>> = self
            .connection
            .prepare_cached("SELECT payload FROM rch_team_members WHERE uid=?1")?
            .query_row([uid], |row| row.get(0))
            .optional()?;
        let Some(payload) = payload else {
            return Ok(None);
        };
        let member: TeamMemberRecord = decode_msgpack(&payload)?;
        let callsign = member.callsign.filter(|name| !name.trim().is_empty());
        Ok(Some(callsign.unwrap_or(member.display_name)))
    }
}

fn insert(
    connection: &Connection,
    row: &VideoStreamRow,
    limit: usize,
) -> Result<bool, RchCoreError> {
    let count: usize = connection.query_row("SELECT COUNT(*) FROM rch_video_streams", [], |r| {
        super::super::sqlite_read_usize(r, 0)
    })?;
    if count >= limit {
        return Ok(false);
    }
    let phone = row.phone.as_ref();
    connection.execute(
        "INSERT INTO rch_video_streams(stream_id,publish_key,name,team_uid,object_id,created_at,revision,device,operator_uid,phone,keep_until) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
        params![
            row.stream_id,
            row.publish_key,
            row.name,
            row.team_uid,
            row.object_id,
            sqlite_u64(row.created_at)?,
            row.tracker.revision,
            row.device,
            row.operator_uid,
            phone.map(|phone| &phone.destination),
            phone.map(|phone| sqlite_u64(phone.keep_until)).transpose()?
        ],
    )?;
    Ok(true)
}

/// Reads the current rows, so a right or a membership that was withdrawn a
/// moment ago no longer counts. A denial wins over a grant.
fn publisher(
    connection: &Connection,
    destination: &str,
    team_uid: &str,
) -> Result<Option<VideoPublisher>, RchCoreError> {
    let mut read = ReadSet::new(connection);
    read.recipients(None, Some(team_uid))?;
    let member = RchCore::from_snapshot(read.snapshot)?.rem_team_member(destination, team_uid);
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
        allowed: !rights.is_empty() && rights.into_iter().all(|granted| granted),
    }))
}

fn list(connection: &Connection) -> Result<Vec<VideoStreamRow>, RchCoreError> {
    let mut statement = connection.prepare(&format!(
        "SELECT {COLUMNS} FROM rch_video_streams ORDER BY created_at,stream_id"
    ))?;
    let rows = statement
        .query_map([], read)?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

fn find(
    connection: &Connection,
    stream_id: [u8; 8],
) -> Result<Option<VideoStreamRow>, RchCoreError> {
    Ok(connection
        .query_row(
            &format!("SELECT {COLUMNS} FROM rch_video_streams WHERE stream_id=?1"),
            [stream_id],
            read,
        )
        .optional()?)
}

/// Part of a transaction, so that a change and its announcement are kept together.
impl RchCommandTransaction<'_> {
    pub fn video_streams(&self) -> Result<Vec<VideoStreamRow>, RchCoreError> {
        list(&self.transaction)
    }

    pub fn video_stream(
        &self,
        stream_id: &[u8; 8],
    ) -> Result<Option<VideoStreamRow>, RchCoreError> {
        find(&self.transaction, *stream_id)
    }

    /// As [`RchSqliteStore::insert_video_stream`].
    pub fn insert_video_stream(
        &self,
        row: &VideoStreamRow,
        limit: usize,
    ) -> Result<bool, RchCoreError> {
        insert(&self.transaction, row, limit)
    }

    /// As [`RchSqliteStore::video_publisher`].
    pub fn video_publisher(
        &self,
        destination: &str,
        team_uid: &str,
    ) -> Result<Option<VideoPublisher>, RchCoreError> {
        publisher(&self.transaction, destination, team_uid)
    }

    /// Changes nothing for a stream that no phone asked for.
    pub fn keep_video_stream(
        &self,
        stream_id: &[u8; 8],
        keep_until: u64,
    ) -> Result<(), RchCoreError> {
        self.transaction.execute(
            "UPDATE rch_video_streams SET keep_until=?2 WHERE stream_id=?1 AND phone IS NOT NULL",
            params![stream_id, sqlite_u64(keep_until)?],
        )?;
        Ok(())
    }

    /// Closes or opens a stream for its publisher, and returns it as it is now.
    pub fn set_video_stream_stopped(
        &self,
        stream_id: &[u8; 8],
        stopped: bool,
    ) -> Result<Option<VideoStreamRow>, RchCoreError> {
        Ok(self
            .transaction
            .query_row(
                &format!(
                    "UPDATE rch_video_streams SET stopped=?2 WHERE stream_id=?1 RETURNING {COLUMNS}"
                ),
                params![stream_id, stopped],
                read,
            )
            .optional()?)
    }

    /// Saves what was observed; false when the stream was removed or changed
    /// meanwhile. One that was stopped meanwhile can't start.
    pub fn save_video_stream_state(
        &self,
        stream_id: &[u8; 8],
        before: &StreamTracker,
        after: &StreamTracker,
    ) -> Result<bool, RchCoreError> {
        let started_at = after.live.map(|live| live.started_at);
        let absent_since = after.live.and_then(|live| live.absent_since);
        let changed = self.transaction.execute(
            "UPDATE rch_video_streams SET revision=?3,started_at=?4,absent_since=?5 WHERE stream_id=?1 AND revision=?2 AND (stopped=0 OR ?4 IS NULL)",
            params![
                stream_id,
                before.revision,
                after.revision,
                started_at.map(sqlite_u64).transpose()?,
                absent_since.map(sqlite_u64).transpose()?
            ],
        )?;
        Ok(changed == 1)
    }

    /// Removes a stream and returns it as it was.
    pub fn delete_video_stream(
        &self,
        stream_id: &[u8; 8],
    ) -> Result<Option<VideoStreamRow>, RchCoreError> {
        Ok(self
            .transaction
            .query_row(
                &format!("DELETE FROM rch_video_streams WHERE stream_id=?1 RETURNING {COLUMNS}"),
                [stream_id],
                read,
            )
            .optional()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(id: u8) -> VideoStreamRow {
        VideoStreamRow {
            stream_id: [id; 8],
            publish_key: format!("key-{id}"),
            name: "Drone 1".into(),
            team_uid: "team".into(),
            object_id: (id == 1).then_some([9; 16]),
            created_at: u64::from(id),
            device: (id == 1).then(|| "drone".into()),
            operator_uid: (id == 1).then(|| "member".into()),
            stopped: false,
            phone: (id == 3).then(|| VideoPhone {
                destination: "phone".into(),
                keep_until: 700,
            }),
            tracker: StreamTracker::default(),
        }
    }

    fn store() -> RchSqliteStore {
        RchSqliteStore::from_connection(Connection::open_in_memory().expect("memory"))
            .expect("store")
    }

    #[test]
    fn streams_are_kept_up_to_a_limit() {
        let mut store = store();
        assert!(store.insert_video_stream(&row(1), 2).expect("insert"));
        assert!(store.insert_video_stream(&row(2), 2).expect("insert"));
        assert!(!store.insert_video_stream(&row(3), 2).expect("full"));
        assert!(store.video_streams().expect("list") == [row(1), row(2)]);
        assert!(store.video_stream(&[2; 8]).expect("get") == Some(row(2)));
        let unit = store.begin_r3akt_command().expect("begin");
        assert!(unit.delete_video_stream(&[2; 8]).expect("delete") == Some(row(2)));
        assert!(unit.delete_video_stream(&[2; 8]).expect("again").is_none());
        unit.commit().expect("commit");
        assert!(store.video_stream(&[2; 8]).expect("get").is_none());
    }

    #[test]
    fn an_older_database_keeps_its_streams() {
        let connection = Connection::open_in_memory().expect("memory");
        initialize(&connection).expect("new");
        connection
            .execute_batch(
                "ALTER TABLE rch_video_streams DROP COLUMN device;
                 ALTER TABLE rch_video_streams DROP COLUMN operator_uid;
                 ALTER TABLE rch_video_streams DROP COLUMN stopped;
                 ALTER TABLE rch_video_streams DROP COLUMN phone;
                 ALTER TABLE rch_video_streams DROP COLUMN keep_until;
                 INSERT INTO rch_video_streams(stream_id,publish_key,name,team_uid,created_at,revision)
                 VALUES(X'0202020202020202','key-2','Drone 1','team',2,0);",
            )
            .expect("old");
        let store = RchSqliteStore::from_connection(connection).expect("store");
        assert!(store.video_streams().expect("list") == [row(2)]);
        assert_eq!(store.team_member_name("member").expect("name"), None);
    }

    #[test]
    fn a_state_is_saved_only_over_the_state_it_was_read_from() {
        let mut store = store();
        store.insert_video_stream(&row(1), 1).expect("insert");
        let before = StreamTracker::default();
        let live = StreamTracker {
            revision: 1,
            live: Some(LiveStream {
                started_at: 100,
                absent_since: Some(120),
            }),
        };
        let unit = store.begin_r3akt_command().expect("begin");
        let save = |id| {
            unit.save_video_stream_state(&[id; 8], &before, &live)
                .expect("save")
        };
        assert!(save(1));
        assert!(!save(1), "stale");
        assert!(!save(5), "unknown");
        let saved = unit.video_stream(&[1; 8]).expect("get").expect("row");
        assert_eq!(saved.tracker, live);
        // Without a commit nothing is kept.
        drop(unit);
        let kept = store.video_stream(&[1; 8]).expect("get").expect("row");
        assert_eq!(kept.tracker, before);
    }

    #[test]
    fn a_stopped_stream_can_end_but_not_start() {
        let mut store = store();
        store.insert_video_stream(&row(1), 1).expect("insert");
        let tracker = |revision, live: bool| StreamTracker {
            revision,
            live: live.then_some(LiveStream {
                started_at: 100,
                absent_since: None,
            }),
        };
        let unit = store.begin_r3akt_command().expect("begin");
        let set = |stopped| {
            unit.set_video_stream_stopped(&[1; 8], stopped)
                .expect("set")
        };
        let save = |before: StreamTracker, after: StreamTracker| {
            unit.save_video_stream_state(&[1; 8], &before, &after)
                .expect("save")
        };
        assert!(save(tracker(0, false), tracker(1, true)));
        assert!(set(true).expect("row").stopped);
        assert!(save(tracker(1, true), tracker(2, false)));
        assert!(!save(tracker(2, false), tracker(3, true)));
        assert!(!set(false).expect("row").stopped);
        assert!(save(tracker(2, false), tracker(3, true)));
        let unknown = unit.set_video_stream_stopped(&[9; 8], true);
        assert!(unknown.expect("set").is_none());
    }

    #[test]
    fn a_phone_and_its_time_are_kept_with_its_stream() {
        let mut store = store();
        let unit = store.begin_r3akt_command().expect("begin");
        assert!(unit.insert_video_stream(&row(2), 2).expect("insert"));
        assert!(unit.insert_video_stream(&row(3), 2).expect("insert"));
        assert!(!unit.insert_video_stream(&row(4), 2).expect("full"));
        assert!(unit.video_stream(&[3; 8]).expect("get") == Some(row(3)));
        for id in [2, 3] {
            unit.keep_video_stream(&[id; 8], 900).expect("keep");
        }
        let kept = |id| {
            unit.video_stream(&[id; 8])
                .expect("get")
                .expect("row")
                .phone
        };
        assert_eq!(kept(3).map(|phone| phone.keep_until), Some(900));
        assert!(kept(2).is_none(), "an operator's stream has no time");
    }

    #[test]
    fn a_wipe_removes_streams_and_their_keys() {
        let mut store = store();
        store.insert_video_stream(&row(1), 1).expect("insert");
        store.wipe_database().expect("wipe");
        assert!(store.video_streams().expect("list").is_empty());
    }
}
