# R3V/1 video announcements

RCH tells team members over LXMF that a live video stream started or ended. The video itself never uses Reticulum: MediaMTX carries it over IP. This page covers the message only. RCH does not send it yet, and REM does not show it yet; the plan is in [#341](https://github.com/FreeTAKTeam/Reticulum-Community-Hub/issues/341).

`r3akt-profile-rch` owns the format: `encode_video_announcement` and `decode_video_announcement`. Clients use that crate instead of a second implementation.

## Wire format

The value of `FIELD_EVENT` (0x0D) is a MessagePack map with one key, `v`, that holds a list:

| Position | Field | Type | Start | End |
|---|---|---|---|---|
| 0 | Version, 1 | integer | yes | yes |
| 1 | Kind: 1 start, 2 end | integer | yes | yes |
| 2 | Stream ID, opaque and random | 8 bytes, binary | yes | yes |
| 3 | Revision | 32-bit integer | yes | yes |
| 4 | Flags: bit 0 is a live stream and is always set; the others are reserved | integer | yes | no |
| 5 | Start time, Unix seconds | integer | yes | no |
| 6 | Validity in minutes, 1 to 65535 | integer | yes | no |
| 7 | Name, 1 to 24 bytes of UTF-8 | text or nil | optional | no |
| 8 | Destination hash of the map object that the stream belongs to | 16 bytes, binary, or nil | optional | no |

- The message holds no address, path or credential. The hub that sent it sets up playback and checks rights at that moment.
- The hub raises the revision at every start, change and end of a stream. A receiver ignores a revision that is not higher than the one it has.
- When the validity has passed, the stream is unconfirmed, not ended.
- A receiver ignores positions after 8, so version 1 can grow. It rejects an unknown version or kind.

## Size

| `FIELD_EVENT` value | Bytes |
|---|---|
| Start with a 19-byte name | 44 |
| Start with a 24-byte name and a map object | 67 |
| End | 17 |

The decoder rejects a start above 128 bytes and an end above 48. These are encoded sizes, not radio measurements.

## Released clients

REM 1.9.5 and R3AKT UAS 0.1.0-alpha.1 ignore this message, because the map has no `event_type`. A bare list would not be safe: REM reads a list that starts with 1 as a compact checklist command, and shows a shorter list as a chat message.
