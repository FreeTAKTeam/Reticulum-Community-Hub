//! R3V/1 video announcements in `FIELD_EVENT`: a stream started or ended.
//!
//! The field value is `{"v": [version, kind, ...]}`, documented in
//! `docs/r3v-video.md`. It is a map, not a bare list, because released REM
//! builds ignore an event map they do not know but misread a list.
use rmpv::Value;

use crate::{FIELD_EVENT, RchProfileError};

/// Longest stream name, in UTF-8 bytes.
pub const VIDEO_NAME_MAX_BYTES: usize = 24;
/// Largest accepted `FIELD_EVENT` value of a start.
pub const VIDEO_START_MAX_BYTES: usize = 128;
/// Largest accepted `FIELD_EVENT` value of an end.
pub const VIDEO_END_MAX_BYTES: usize = 48;

const KEY: &str = "v";
const VERSION: u64 = 1;
const KIND_START: u64 = 1;
const KIND_END: u64 = 2;
/// Bit 0 of the flags: a live stream. The other bits are reserved.
const FLAG_LIVE: u64 = 1;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VideoAnnouncement {
    Start(VideoStart),
    End(VideoEnd),
}

/// A live stream that the hub confirmed as readable. It holds no address or
/// credential: the hub that sent it sets up playback.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VideoStart {
    /// Opaque ID, random per registered stream.
    pub stream_id: [u8; 8],
    /// Raised by the hub at every start, change and end of this stream.
    pub revision: u32,
    /// Unix seconds.
    pub started_at: u64,
    /// Minutes after which the receiver shows the stream as unconfirmed.
    pub valid_for_minutes: u16,
    pub name: Option<String>,
    /// Destination hash of the map object that the stream belongs to.
    pub object_id: Option<[u8; 16]>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VideoEnd {
    pub stream_id: [u8; 8],
    pub revision: u32,
}

/// Encodes LXMF fields that hold one announcement.
///
/// # Errors
/// Rejects a zero validity and a blank, padded, oversized or control-character name.
pub fn encode_video_announcement(
    announcement: &VideoAnnouncement,
) -> Result<Vec<u8>, RchProfileError> {
    let items = match announcement {
        VideoAnnouncement::Start(start) => start_items(start)?,
        VideoAnnouncement::End(end) => vec![
            Value::from(VERSION),
            Value::from(KIND_END),
            Value::Binary(end.stream_id.to_vec()),
            Value::from(end.revision),
        ],
    };
    let event = Value::Map(vec![(Value::from(KEY), Value::Array(items))]);
    let fields = Value::Map(vec![(Value::from(FIELD_EVENT), event)]);
    let mut bytes = Vec::new();
    rmpv::encode::write_value(&mut bytes, &fields)
        .map_err(|error| RchProfileError::Encode(error.to_string()))?;
    Ok(bytes)
}

fn start_items(start: &VideoStart) -> Result<Vec<Value>, RchProfileError> {
    if start.valid_for_minutes == 0 {
        return Err(RchProfileError::Encode(
            "video validity must not be zero".into(),
        ));
    }
    if let Some(name) = &start.name {
        check_name(name).map_err(|reason| RchProfileError::Encode(reason.into()))?;
    }
    let mut items = vec![
        Value::from(VERSION),
        Value::from(KIND_START),
        Value::Binary(start.stream_id.to_vec()),
        Value::from(start.revision),
        Value::from(FLAG_LIVE),
        Value::from(start.started_at),
        Value::from(start.valid_for_minutes),
    ];
    // Trailing optional positions are left out; a missing name before an object is nil.
    if start.name.is_some() || start.object_id.is_some() {
        items.push(start.name.as_deref().map_or(Value::Nil, Value::from));
    }
    if let Some(object_id) = &start.object_id {
        items.push(Value::Binary(object_id.to_vec()));
    }
    Ok(items)
}

/// Decodes the announcement in LXMF fields, or `None` when they hold none.
/// Positions after the known ones are ignored, so version 1 can grow.
///
/// # Errors
/// Rejects malformed fields, unknown versions and kinds, invalid values and
/// events above the size limits.
pub fn decode_video_announcement(
    mut fields: &[u8],
) -> Result<Option<VideoAnnouncement>, RchProfileError> {
    let fields = rmpv::decode::read_value(&mut fields)
        .map_err(|error| RchProfileError::Decode(error.to_string()))?;
    let Value::Map(fields) = &fields else {
        return Err(invalid("LXMF fields are not a map"));
    };
    let Some((_, event)) = fields
        .iter()
        .find(|(key, _)| key.as_i64() == Some(FIELD_EVENT))
    else {
        return Ok(None);
    };
    let Some((_, items)) = event
        .as_map()
        .and_then(|entries| entries.iter().find(|(key, _)| key.as_str() == Some(KEY)))
    else {
        return Ok(None);
    };
    let Value::Array(items) = items else {
        return Err(invalid("video announcement is not a list"));
    };
    let number = |index: usize| items.get(index).and_then(Value::as_u64);
    match number(0) {
        Some(VERSION) => {}
        Some(version) => {
            return Err(RchProfileError::Decode(format!(
                "unsupported video announcement version {version}"
            )));
        }
        None => return Err(invalid("video announcement has no version")),
    }
    let kind = number(1).ok_or_else(|| invalid("video announcement has no kind"))?;
    let stream_id =
        binary(items.get(2)).ok_or_else(|| invalid("video stream ID must be 8 bytes"))?;
    let revision = number(3)
        .and_then(|value| u32::try_from(value).ok())
        .ok_or_else(|| invalid("video revision must be a 32-bit number"))?;
    match kind {
        KIND_START => {
            check_size(event, VIDEO_START_MAX_BYTES)?;
            if number(4).is_none_or(|flags| flags & FLAG_LIVE == 0) {
                return Err(invalid("video start is not a live stream"));
            }
            let name = match items.get(7) {
                None | Some(Value::Nil) => None,
                Some(value) => {
                    let name = value
                        .as_str()
                        .ok_or_else(|| invalid("video name is not text"))?;
                    check_name(name).map_err(invalid)?;
                    Some(name.to_string())
                }
            };
            let object_id = match items.get(8) {
                None | Some(Value::Nil) => None,
                value => {
                    Some(binary(value).ok_or_else(|| invalid("video object ID must be 16 bytes"))?)
                }
            };
            Ok(Some(VideoAnnouncement::Start(VideoStart {
                stream_id,
                revision,
                started_at: number(5).ok_or_else(|| invalid("video start has no start time"))?,
                valid_for_minutes: number(6)
                    .and_then(|value| u16::try_from(value).ok())
                    .filter(|value| *value > 0)
                    .ok_or_else(|| invalid("video validity must be 1 to 65535 minutes"))?,
                name,
                object_id,
            })))
        }
        KIND_END => {
            check_size(event, VIDEO_END_MAX_BYTES)?;
            Ok(Some(VideoAnnouncement::End(VideoEnd {
                stream_id,
                revision,
            })))
        }
        kind => Err(RchProfileError::Decode(format!(
            "unsupported video announcement kind {kind}"
        ))),
    }
}

fn invalid(reason: &str) -> RchProfileError {
    RchProfileError::Decode(reason.into())
}

fn binary<const N: usize>(value: Option<&Value>) -> Option<[u8; N]> {
    match value {
        Some(Value::Binary(bytes)) => bytes.as_slice().try_into().ok(),
        _ => None,
    }
}

fn check_name(name: &str) -> Result<(), &'static str> {
    if name.is_empty()
        || name.len() > VIDEO_NAME_MAX_BYTES
        || name.trim() != name
        || name.chars().any(char::is_control)
    {
        return Err("video name must be 1 to 24 bytes of trimmed text without control characters");
    }
    Ok(())
}

/// Measures the re-encoded value, so padding with extra positions counts too.
fn check_size(event: &Value, limit: usize) -> Result<(), RchProfileError> {
    let mut bytes = Vec::new();
    rmpv::encode::write_value(&mut bytes, event)
        .map_err(|error| RchProfileError::Decode(error.to_string()))?;
    if bytes.len() > limit {
        return Err(RchProfileError::Decode(format!(
            "video announcement is {} bytes, above the {limit}-byte limit",
            bytes.len()
        )));
    }
    Ok(())
}
