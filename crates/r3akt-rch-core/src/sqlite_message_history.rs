//! Durable history and bounded runtime hydration; presentation is never the history owner.
use super::{
    ChatAttachmentRecord, Connection, MessageRecord, RchCoreError, RchSqliteStore, SqlValue, Value,
    decode_msgpack, encode_msgpack, message_queue_projection, params, params_from_iter,
    sqlite_read_usize, sqlite_u64,
};
use std::fmt::Write;

#[cfg(test)]
mod tests;

const ACTIVE_DELIVERY_COUNT_SQL: &str =
    "SELECT COUNT(*) FROM rch_broker_dispatch WHERE state IN ('pending','admitted')";

pub const RECENT_MESSAGE_COUNT: usize = 500;
pub const RECENT_MESSAGE_BYTES: usize = 32 * 1024 * 1024;
pub const RECENT_MESSAGE_IDLE_MS: i64 = 30 * 60 * 1000;

/// Conservative retained-heap estimate, including JSON containers and their strings.
#[must_use]
pub fn json_resident_bytes(value: &Value) -> usize {
    match value {
        Value::String(text) => text.capacity().saturating_add(32),
        Value::Array(values) => values.iter().fold(
            values
                .capacity()
                .saturating_mul(std::mem::size_of::<Value>()),
            |bytes, value| bytes.saturating_add(json_resident_bytes(value)),
        ),
        Value::Object(values) => values.iter().fold(0_usize, |bytes, (key, value)| {
            bytes
                .saturating_add(key.capacity())
                .saturating_add(128)
                .saturating_add(json_resident_bytes(value))
        }),
        _ => 32,
    }
}
impl MessageRecord {
    pub fn estimated_resident_bytes(&self) -> usize {
        let strings = [
            &self.message_id,
            &self.sender,
            &self.content,
            &self.delivery_method,
            &self.delivery_policy_reason,
            &self.delivery_state,
        ];
        let mut bytes = strings.iter().fold(4096_usize, |bytes, text| {
            bytes.saturating_add(text.capacity())
        });
        for text in [&self.topic_id, &self.destination].into_iter().flatten() {
            bytes = bytes.saturating_add(text.capacity());
        }
        bytes = bytes.saturating_add(json_resident_bytes(&self.delivery_metadata));
        bytes = bytes.saturating_add(
            self.attachments
                .capacity()
                .saturating_mul(std::mem::size_of::<ChatAttachmentRecord>()),
        );
        for item in &self.attachments {
            bytes = bytes
                .saturating_add(item.category.capacity())
                .saturating_add(item.name.capacity())
                .saturating_add(item.media_type.as_ref().map_or(0, String::capacity));
        }
        bytes
    }
}

pub(super) fn write_message(
    connection: &Connection,
    record: &MessageRecord,
) -> Result<(), RchCoreError> {
    let queue = message_queue_projection(record);
    let direction = if record.delivery_metadata["direction"].as_str() == Some("inbound") {
        "inbound"
    } else {
        "outbound"
    };
    let hidden = record.delivery_metadata["fanout_channel"]
        .as_str()
        .is_some_and(|channel| {
            matches!(
                channel,
                "rem_checklist_command"
                    | "rem_log_command"
                    | "rem_eam_command"
                    | "rem_telemetry_command"
                    | "rem_marker_command"
                    | "rem_marker_link_command"
                    | "rem_zone_command"
                    | "rem_video_event"
            )
        });
    let (scope, source) = super::sqlite_chat_pages::scope_projection(record);
    let resident_bytes = i64::try_from(record.estimated_resident_bytes())
        .map_err(|e| RchCoreError::Encode(e.to_string()))?;
    let payload = encode_msgpack(record)?;
    let mut statement = connection.prepare_cached(
        "INSERT INTO rch_messages(
            message_id,delivery_state,dispatch_status,next_attempt_at_ts_ms,attempts,priority,
            batch_id,created_ts_ms,scope,chat_source,topic_id,destination,sender,direction,
            chat_visible,cache_activity_ts_ms,resident_bytes,payload
         ) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18)
         ON CONFLICT(message_id COLLATE NOCASE) DO UPDATE SET
            message_id=excluded.message_id,
            delivery_state=excluded.delivery_state,
            dispatch_status=excluded.dispatch_status,
            next_attempt_at_ts_ms=excluded.next_attempt_at_ts_ms,
            attempts=excluded.attempts,
            priority=excluded.priority,
            batch_id=excluded.batch_id,
            created_ts_ms=excluded.created_ts_ms,
            scope=excluded.scope,
            chat_source=excluded.chat_source,
            topic_id=excluded.topic_id,
            destination=excluded.destination,
            sender=excluded.sender,
            direction=excluded.direction,
            chat_visible=excluded.chat_visible,
            cache_activity_ts_ms=excluded.cache_activity_ts_ms,
            resident_bytes=excluded.resident_bytes,
            payload=excluded.payload",
    )?;
    statement.execute(rusqlite::params![
        record.message_id.as_str(),
        queue.delivery_state.as_str(),
        queue.dispatch_status.as_str(),
        queue.next_attempt_at_ts_ms,
        queue.attempts,
        queue.priority,
        queue.batch_id.as_deref(),
        queue.created_ts_ms,
        scope,
        source,
        record.topic_id.as_deref(),
        record.destination.as_deref(),
        record.sender.as_str(),
        direction,
        i64::from(!hidden),
        super::utc_now_ms(),
        resident_bytes,
        payload,
    ])?;
    Ok(())
}

/// Message counts for one fixed-width traffic histogram bucket.
///
/// `failed` is the subset of `sent` whose delivery state is `failed`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize)]
pub struct MessageTrafficBucket {
    pub received: u64,
    pub sent: u64,
    pub failed: u64,
}

/// Filters preserve the existing chat API's exact string comparisons.
#[derive(Default)]
pub struct ChatHistoryFilter<'a> {
    pub direction: Option<&'a str>,
    pub topic_id: Option<&'a str>,
    pub destination: Option<&'a str>,
    pub source: Option<&'a str>,
}
impl RchSqliteStore {
    pub fn message_by_id(&self, id: &str) -> Result<Option<MessageRecord>, RchCoreError> {
        use rusqlite::OptionalExtension;
        let payload: Option<Vec<u8>> = self
            .connection
            .query_row(
                "SELECT payload FROM rch_messages WHERE message_id=?1 COLLATE NOCASE",
                [id],
                |row| row.get(0),
            )
            .optional()?;
        payload.as_deref().map(decode_msgpack).transpose()
    }
    pub fn chat_history(
        &self,
        filter: &ChatHistoryFilter<'_>,
        limit: usize,
    ) -> Result<Vec<MessageRecord>, RchCoreError> {
        let mut sql = "SELECT payload FROM rch_messages WHERE chat_visible=1".to_string();
        let mut values = Vec::new();
        for (column, value) in [
            ("direction", filter.direction),
            ("topic_id", filter.topic_id),
            ("destination", filter.destination),
            ("sender", filter.source),
        ] {
            if let Some(value) = value {
                values.push(SqlValue::Text(value.into()));
                write!(&mut sql, " AND {column}=?{}", values.len())
                    .map_err(|e| RchCoreError::Encode(e.to_string()))?;
            }
        }
        // Stable descending timestamp sort over the former ascending-id presentation vector.
        values.push(SqlValue::Integer(sqlite_u64(
            u64::try_from(limit).map_err(|e| RchCoreError::Encode(e.to_string()))?,
        )?));
        write!(
            &mut sql,
            " ORDER BY created_ts_ms DESC,id ASC LIMIT ?{}",
            values.len()
        )
        .map_err(|e| RchCoreError::Encode(e.to_string()))?;
        let mut query = self.connection.prepare(&sql)?;
        let rows = query.query_map(params_from_iter(values), |row| row.get::<_, Vec<u8>>(0))?;
        rows.map(|row| decode_msgpack(&row?)).collect()
    }

    /// Count durable messages per fixed-width bucket starting at `start_ts_ms`.
    ///
    /// Inbound rows count as received; every other row counts as sent by the hub,
    /// with failed deliveries also counted in `failed`.
    pub fn message_traffic(
        &self,
        start_ts_ms: i64,
        bucket_ms: i64,
        bucket_count: usize,
    ) -> Result<Vec<MessageTrafficBucket>, RchCoreError> {
        if bucket_ms <= 0 {
            return Err(RchCoreError::Encode(
                "message traffic bucket width must be positive".into(),
            ));
        }
        let span = i64::try_from(bucket_count)
            .ok()
            .and_then(|count| count.checked_mul(bucket_ms))
            .ok_or_else(|| RchCoreError::Encode("message traffic window overflows".into()))?;
        let end_ts_ms = start_ts_ms.saturating_add(span);
        let mut buckets = vec![MessageTrafficBucket::default(); bucket_count];
        let mut query = self.connection.prepare(
            "SELECT (created_ts_ms - ?1) / ?2 AS bucket, \
                    direction = 'inbound' AS inbound, \
                    delivery_state = 'failed' AS failed, \
                    COUNT(*) \
             FROM rch_messages \
             WHERE created_ts_ms >= ?1 AND created_ts_ms < ?3 \
             GROUP BY bucket, inbound, failed",
        )?;
        let mut rows = query.query(params![start_ts_ms, bucket_ms, end_ts_ms])?;
        while let Some(row) = rows.next()? {
            let index = sqlite_read_usize(row, 0)?;
            let inbound: bool = row.get(1)?;
            let failed: bool = row.get(2)?;
            let count = u64::try_from(row.get::<_, i64>(3)?)
                .map_err(|e| RchCoreError::Decode(e.to_string()))?;
            let Some(bucket) = buckets.get_mut(index) else {
                return Err(RchCoreError::Decode(format!(
                    "message traffic bucket {index} outside {bucket_count} buckets"
                )));
            };
            if inbound {
                bucket.received = bucket.received.saturating_add(count);
            } else {
                bucket.sent = bucket.sent.saturating_add(count);
                if failed {
                    bucket.failed = bucket.failed.saturating_add(count);
                }
            }
        }
        Ok(buckets)
    }

    /// Active dispatch operations are durable, whether or not their parent is resident.
    pub fn message_history_counts(&self) -> Result<(usize, usize), RchCoreError> {
        let history = self.row_count("rch_messages")?;
        let active = self
            .connection
            .query_row(ACTIVE_DELIVERY_COUNT_SQL, [], |row| {
                sqlite_read_usize(row, 0)
            })?;
        Ok((history, active))
    }
    pub fn recent_messages(&self) -> Result<Vec<MessageRecord>, RchCoreError> {
        let mut query=self.connection.prepare("SELECT id,payload,resident_bytes FROM rch_messages WHERE resident_bytes<=?1 AND cache_activity_ts_ms>=?3 ORDER BY created_ts_ms DESC,id DESC LIMIT ?2")?;
        let mut rows = query.query(params![
            sqlite_u64(RECENT_MESSAGE_BYTES as u64)?,
            sqlite_u64(RECENT_MESSAGE_COUNT as u64)?,
            super::utc_now_ms().saturating_sub(RECENT_MESSAGE_IDLE_MS)
        ])?;
        let mut bytes = 0_usize;
        let mut messages = Vec::new();
        while let Some(row) = rows.next()? {
            let projected = sqlite_read_usize(row, 2)?;
            if bytes.saturating_add(projected) > RECENT_MESSAGE_BYTES {
                break;
            }
            let payload: Vec<u8> = row.get(1)?;
            if payload.len() > RECENT_MESSAGE_BYTES {
                continue;
            }
            let message: MessageRecord = decode_msgpack(&payload)?;
            let retained = message.estimated_resident_bytes();
            if bytes.saturating_add(retained) > RECENT_MESSAGE_BYTES {
                break;
            }
            bytes = bytes.saturating_add(retained);
            messages.push((row.get::<_, i64>(0)?, message));
        }
        messages.sort_by_key(|(id, _)| *id);
        Ok(messages.into_iter().map(|(_, message)| message).collect())
    }
}
