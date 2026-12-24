//! R3V/1 golden bytes were produced with Python's `msgpack`, not with this crate.
use r3akt_profile_rch::{
    EventEnvelope, FIELD_EVENT, VIDEO_NAME_MAX_BYTES, VideoAnnouncement, VideoEnd, VideoStart,
    decode_events, decode_video_announcement, encode_events, encode_video_announcement,
};
use rmpv::Value;

const NAMED: &str =
    "810d81a176980101c40801020304050607080701ce6b2c8d9f1eb344726f6e652031206e6f727468207269646765";
const FULL: &str = "810d81a176990101c40801020304050607080701ce6b2c8d9f1eb344726f6e652031206e6f727468207269646765c410a0a1a2a3a4a5a6a7a8a9aaabacadaeaf";
const NAMELESS: &str = "810d81a176970101c40801020304050607080701ce6b2c8d9f1e";
const OBJECT_ONLY: &str =
    "810d81a176990101c40801020304050607080701ce6b2c8d9f1ec0c410a0a1a2a3a4a5a6a7a8a9aaabacadaeaf";
const END: &str = "810d81a176940102c408010203040506070808";

const STREAM: [u8; 8] = [1, 2, 3, 4, 5, 6, 7, 8];
const OBJECT: [u8; 16] = [
    0xa0, 0xa1, 0xa2, 0xa3, 0xa4, 0xa5, 0xa6, 0xa7, 0xa8, 0xa9, 0xaa, 0xab, 0xac, 0xad, 0xae, 0xaf,
];

fn hex(input: &str) -> Vec<u8> {
    (0..input.len())
        .step_by(2)
        .map(|index| u8::from_str_radix(&input[index..index + 2], 16).expect("hex byte"))
        .collect()
}

fn start(name: Option<&str>, object: bool) -> VideoStart {
    VideoStart {
        stream_id: STREAM,
        revision: 7,
        started_at: 1_798_081_951,
        valid_for_minutes: 30,
        name: name.map(str::to_string),
        object_id: object.then_some(OBJECT),
    }
}

fn announcement(items: Vec<Value>) -> Vec<u8> {
    let event = Value::Map(vec![(Value::from("v"), Value::Array(items))]);
    let fields = Value::Map(vec![(Value::from(FIELD_EVENT), event)]);
    let mut bytes = Vec::new();
    rmpv::encode::write_value(&mut bytes, &fields).expect("encode");
    bytes
}

fn start_items() -> Vec<Value> {
    vec![
        Value::from(1),
        Value::from(1),
        Value::Binary(STREAM.to_vec()),
        Value::from(7),
        Value::from(1),
        Value::from(1_798_081_951_u64),
        Value::from(30),
        Value::from("Drone 1"),
    ]
}

#[test]
fn golden_fixtures_encode_and_decode() {
    let name = Some("Drone 1 north ridge");
    let end = VideoEnd {
        stream_id: STREAM,
        revision: 8,
    };
    for (fixture, value) in [
        (NAMED, VideoAnnouncement::Start(start(name, false))),
        (FULL, VideoAnnouncement::Start(start(name, true))),
        (NAMELESS, VideoAnnouncement::Start(start(None, false))),
        (OBJECT_ONLY, VideoAnnouncement::Start(start(None, true))),
        (END, VideoAnnouncement::End(end)),
    ] {
        let bytes = hex(fixture);
        assert_eq!(encode_video_announcement(&value).expect("encode"), bytes);
        assert_eq!(
            decode_video_announcement(&bytes).expect("decode"),
            Some(value)
        );
    }
}

#[test]
fn largest_values_stay_within_the_lora_targets() {
    // RCH #341 targets 96 bytes for a start and 32 for an end; the field key takes 2 bytes more.
    let largest = VideoStart {
        revision: u32::MAX,
        started_at: u64::MAX,
        valid_for_minutes: u16::MAX,
        ..start(Some(&"x".repeat(VIDEO_NAME_MAX_BYTES)), true)
    };
    let bytes = encode_video_announcement(&VideoAnnouncement::Start(largest)).expect("start");
    assert!(bytes.len() - 2 <= 96, "{} bytes", bytes.len() - 2);

    let end = VideoEnd {
        stream_id: STREAM,
        revision: u32::MAX,
    };
    let bytes = encode_video_announcement(&VideoAnnouncement::End(end)).expect("end");
    assert!(bytes.len() - 2 <= 32, "{} bytes", bytes.len() - 2);
}

#[test]
fn invalid_starts_are_not_encoded() {
    for name in ["", " padded", "line\nbreak", "1234567890123456789012345"] {
        let value = VideoAnnouncement::Start(start(Some(name), false));
        assert!(encode_video_announcement(&value).is_err(), "{name:?}");
    }
    let value = VideoAnnouncement::Start(VideoStart {
        valid_for_minutes: 0,
        ..start(None, false)
    });
    assert!(encode_video_announcement(&value).is_err());
}

#[test]
fn malformed_and_unknown_announcements_are_rejected() {
    let valid = decode_video_announcement(&announcement(start_items())).expect("valid");
    assert!(valid.is_some());

    for (index, value) in [
        (0, Value::from(2)),
        (0, Value::Nil),
        (1, Value::from(3)),
        (2, Value::Binary(vec![0; 7])),
        (2, Value::from("12345678")),
        (3, Value::from(u64::from(u32::MAX) + 1)),
        (3, Value::from(-1)),
        (4, Value::from(2)),
        (5, Value::Nil),
        (6, Value::from(0)),
        (7, Value::from("1234567890123456789012345")),
        (7, Value::from(5)),
    ] {
        let mut items = start_items();
        items[index] = value;
        assert!(
            decode_video_announcement(&announcement(items)).is_err(),
            "position {index}"
        );
    }
    for length in 0..7 {
        let items = start_items()[..length].to_vec();
        assert!(
            decode_video_announcement(&announcement(items)).is_err(),
            "{length} positions"
        );
    }
    assert!(decode_video_announcement(&[]).is_err());
    assert!(decode_video_announcement(&hex("9101")).is_err());
    assert!(decode_video_announcement(&hex(FULL)[..40]).is_err());
}

#[test]
fn later_positions_are_ignored_up_to_the_size_limit() {
    let mut items = start_items();
    items.extend([Value::Nil, Value::from("later")]);
    let decoded = decode_video_announcement(&announcement(items.clone())).expect("decode");
    assert!(matches!(decoded, Some(VideoAnnouncement::Start(_))));

    items.push(Value::from("x".repeat(128)));
    assert!(decode_video_announcement(&announcement(items)).is_err());

    let mut end = start_items()[..4].to_vec();
    end[1] = Value::from(2);
    end.push(Value::from("x".repeat(48)));
    assert!(decode_video_announcement(&announcement(end)).is_err());
}

#[test]
fn ordinary_messages_hold_no_announcement() {
    let event = EventEnvelope {
        event_id: None,
        source: None,
        timestamp: None,
        event_type: "mission.joined".into(),
        command_id: None,
        correlation_id: None,
        topics: Vec::new(),
        payload: serde_json::Value::Null,
    };
    let bytes = encode_events(&[event]).expect("event");
    assert_eq!(decode_video_announcement(&bytes).expect("event"), None);
    assert_eq!(decode_video_announcement(&hex("80")).expect("empty"), None);
}

/// Released clients must drop the message. R3AKT UAS and REM keep an entry of
/// field 13 only when it has an `event_type`; REM also needs the value to be a
/// map, because it reads a list that starts with 1 as a checklist command and
/// shows a short one as a chat message.
#[test]
fn released_clients_see_an_event_they_do_not_know() {
    for fixture in [NAMED, FULL, NAMELESS, OBJECT_ONLY, END] {
        let bytes = hex(fixture);
        assert!(decode_events(&bytes).is_err());

        let fields = rmpv::decode::read_value(&mut bytes.as_slice()).expect("fields");
        let event = &fields.as_map().expect("fields map")[0].1;
        let entries = event.as_map().expect("event map");
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].0.as_str(), Some("v"));
        assert!(rmpv::ext::from_value::<EventEnvelope>(event.clone()).is_err());
    }
}
