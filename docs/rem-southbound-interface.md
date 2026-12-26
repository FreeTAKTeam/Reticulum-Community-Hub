# REM Southbound Interface

RCH emits REM-capable southbound messages as LXMF `FIELD_COMMANDS` (`0x09`)
payloads. Each command entry uses the reduced REM signature only:

```json
{
  "command_type": "checklist.task.status.set",
  "args": {
    "checklist_uid": "checklist-1",
    "task_uid": "task-1",
    "user_status": "COMPLETE"
  }
}
```

The southbound wire payload does not include legacy envelope metadata such as
`command_id`, `correlation_id`, `source`, `timestamp`, or `topics`. RCH also
does not emit an alternate encoded compatibility payload such as
`_lxmf_fields_msgpack_b64`. The Reticulum message body for REM commands is a
small placeholder (`cmd`), while the command data lives in `FIELD_COMMANDS`.
When the Rust server uses the LXMF-rs ZeroMQ SDK path, REM `auto` delivery is
submitted to the daemon as a propagated send so the reduced command payload is
queued through the selected propagation node instead of attempting a direct
link-first send.

## Common Shape

Every REM command is carried as:

```json
{
  "9": [
    {
      "command_type": "<operation>",
      "args": {}
    }
  ]
}
```

`args` contains only the operation data required by the receiving REM command.
Null values are omitted. IDs are sent as plain trimmed strings.

`checklist.upload` adds a native `snapshot` object beside `args`:

```json
{
  "command_type": "checklist.upload",
  "args": {
    "checklist_uid": "checklist-1",
    "mission_uid": "mission-1"
  },
  "snapshot": {}
}
```

## Command Inventory

Checklist commands:

- `checklist.create.online`
- `checklist.upload`
- `checklist.task.row.add`
- `checklist.task.row.delete`
- `checklist.task.row.style.set`
- `checklist.task.cell.set`
- `checklist.task.status.set`

Mission/log commands:

- `mission.registry.log_entry.upsert`

EAM commands:

- `mission.registry.eam.upsert`
- `mission.registry.eam.delete`

Telemetry and mission-content commands:

- `mission.registry.telemetry.upsert`
- `mission.registry.mission.marker.link`
- `mission.registry.mission.marker.unlink`
- `mission.registry.mission.zone.link`
- `mission.registry.mission.zone.unlink`

Some mission-content operations are ahead of current REM UI/runtime support.
They still use the same reduced signature so the southbound protocol has one
forward-compatible shape.

## Map Marker Replication

Point markers use one canonical `object_destination_hash` on every node and
the shared `r3akt-map-core` marker API representation as the replica payload.

REM to RCH: REM sends the standard mission command envelope in
`FIELD_COMMANDS` with `FIELD_GROUP` set to its active TEAM UID:

Clients can use `r3akt_profile_rch::encode_commands_for_team` to encode those
fields. Pass the canonical TEAM UID for fanout, or `None` for legacy unscoped
commands; RCH checks the sender's team membership when receiving the command.

- `mission.marker.create` with `object_destination_hash` (32 hex characters,
  minted by REM), `marker_type`, `symbol`, `name`, `category`, `lat`, `lon`
  and optional `notes`. RCH keeps the supplied identifier; repeating the same
  create is an idempotent replay, and reusing the identifier for different
  fields is rejected. Without the field, RCH mints an identifier as before.
- `mission.marker.patch` (`object_destination_hash`, `name`),
  `mission.marker.position.patch` (`object_destination_hash`, `lat`, `lon`)
  and `mission.marker.delete` (`object_destination_hash`).

These commands require `mission.content.write`. Accepted team-scoped commands
are relayed to the TEAM's REM destinations with the resulting event.

RCH to REM: every replica arrives in `FIELD_EVENT` (`0x0D`) as

```json
{
  "13": {
    "event_type": "mission.marker.created",
    "payload": { "object_destination_hash": "...", "type": "fire", "symbol": "fire",
                 "name": "Ridge", "category": "incident", "notes": null,
                 "position": { "lat": 44.5, "lon": -1.25 }, "origin_rch": "...",
                 "created_at": "...", "updated_at": "...", "time": "...",
                 "stale_at": "..." },
    "source": { "rns_identity": "<rch identity>" }
  }
}
```

A marker goes stale one day after its last change, and `stale_at` in marker API
responses and replicas says when. Maps stop drawing a stale marker; it stays
stored until deleted, and a move or rename restarts its lifetime. `ttl_seconds`
on an HTTP or mission-command create gives the marker its own lifetime instead
(0 or absent keeps one day). A replica's `stale_at` is kept when it is later
than its `updated_at`; one equal to it (the shape older senders wrote) means
the default. Activity telemetry still omits `stale_at`.

`event_type` is `mission.marker.created`, `mission.marker.updated`,
`mission.marker.position.updated` or `mission.marker.deleted`. Relayed REM
commands use RCH's full event envelope (`event_id`, `timestamp`, `topics` in
addition); receivers read only `event_type` and `payload`. Marker changes
made through the RCH API to REM recipients also carry the legacy marker-as-telemetry
`mission.registry.telemetry.upsert` command for older REM builds; current REM
applies the event and ignores telemetry whose `object_type` is `marker`.

Receivers rebuild the marker with `r3akt_map_core::replica::from_api_value`
(the same validation as local creation) and keep the copy with the later
`updated_at` (`replica::supersedes`). Deletes remove the identifier; there
are no tombstones, so a delete can be undone by an older replica that
arrives later.

### Picture markers

A picture marker ([r3akt-uas #19](https://github.com/FreeTAKTeam/r3akt-uas/issues/19))
is one LXMF message built with
`r3akt_profile_rch::encode_commands_for_team_with_image(commands, team, Some(("jpg", thumbnail)))`:
field `0x09` holds `mission.marker.create` with `marker_type`, `symbol` and
`category` set to `picture`, a client-supplied `object_destination_hash`
(required for pictures) and a `picture` object
(`thumbnail{media_type,width,height,sha256}`, optional `captured_at`,
`camera{lat,lon,altitude_m,altitude_reference,heading_deg,gimbal_pitch_deg,gimbal_yaw_deg}`
with unknown values omitted, and `crop` `centre` or `ai_box`); field `0x0B`
is the TEAM UID and standard `FIELD_IMAGE` (`0x06`) is `["jpg", <thumbnail bytes>]`.
The picture ID is that message's LXMF message ID (64 hex characters). RCH
rejects a create whose thumbnail does not match `picture.thumbnail.sha256`,
stores the thumbnail, adds `picture.message_id` to the marker's API value
and relays field `0x06` with the `mission.marker.created` event to the TEAM
(never back to the sender). REM decodes the relay with
`r3akt_map_core::marker_picture::decode_relay`, which drops a thumbnail whose
digest does not match.

`mission.marker.picture.upload` (`object_destination_hash`, `message_id`,
`media_type`, `width`, `height`, `sha256`, plus field `0x06`, no `0x0B`)
stores the reduced image on RCH only. It is accepted only from the marker's
writer, with matching SHA-256, after the marker message; otherwise the result
is rejected with `unauthorized`, `invalid_payload`, `unknown_picture` or
`conflict`. `mission.marker.picture.get` (`message_id`, optional `0x0B`) is
answered to the requester only in `0x0A` with `result.status` `ok` (plus
`sha256`, `media_type`, `width`, `height`, `size` and field `0x06`),
`pending`, `unavailable`, or `unauthorized` when the requester may not read
markers (`mission.marker.list` rules, including TEAM scope) or is not in the
TEAM that got the picture. That TEAM is stored with the picture. Without a
stored TEAM, the TEAMs of the marker's writer count. Each answer has
the request's own ID in `command_id` and the picture ID in `correlation_id`.

The marker itself follows the same rule, because its `picture` object tells
where the camera was. `mission.marker.list` leaves out the pictures of TEAMs
that the requester is not in, and with `0x0B` it holds only that TEAM's
pictures. `mission.marker.patch`, `mission.marker.position.patch` and
`mission.marker.delete` on another TEAM's picture marker are answered as for
an unknown marker; the marker's writer may always change it. The resulting
event goes to the picture's TEAM, also when the sender's `0x0B` names another
of its TEAMs. Changes made through the RCH API reach only roster clients in
that TEAM, reported as `picture_team` for the others, and are not recorded as
telemetry. The telemetry collector leaves out an origin whose marker is
another TEAM's picture. Markers without a `picture` object are not limited to
a TEAM. An operator can still send any marker to one contact with **Send**.

### Explicit delivery to Sideband, Columba and REM

In the Rust server's map, select a marker, choose **Send**, and enter the
recipient's LXMF delivery address. `POST /api/markers/{object_destination_hash}/share`
accepts `{"destination":"<32 hex characters>"}` and queues exactly that
destination through the existing durable outbound queue. API authentication,
outbound allowlists and identity bans still apply. A `202` response means
queued, not delivered; Messages tracks the subsequent delivery status.
Older backends without this endpoint cannot use this action; their other
marker operations are unchanged.

RCH API marker notifications, explicit shares and REM peer marker sends use
`r3akt_map_core::marker_wire`. Their upserts add standard numeric LXMF field
`0x03`, a plain list of `[object_hash_bytes, source_seconds,
packed_telemeter_bytes, [icon, foreground_bytes, background_bytes]]`.
Sideband is the reference implementation. This places the object separately
from the hub/sender's GPS position; field `0x02` is intentionally absent.
Name and notes are in the Information sensor; map labels are still chosen
by each receiving application. Sideband's telemetry trust setting must permit
the sender. RCH and REM still consume the full replica in field `0x0D`.

Marker creation and updates through the RCH API automatically reach current
non-REM roster clients using the same standard field `0x03` stream and field
`0x0D` replica as explicit sharing, without REM field `0x09` commands. The
message body is `Map marker: <name>`. Announced-only peers are not subscribed;
the existing runtime freshness gate, outbound allowlist, bans and blackholes
still apply. Paused and text-only clients are skipped. Marker notification
events report `skipped_reasons` counts and `skipped_recipients` with each
destination and reason for these policy exclusions.
Deletes and mission marker link/unlink commands remain REM-only, reported as
`standard_marker_delete_unsupported` and `rem_command_required` for non-REM
recipients. Delivery modes, retries and TEAM routing are unchanged. Explicit
sharing does not subscribe a contact to future updates.
Numeric collector command `1` still returns stored telemetry streams; this
action is a push and does not add map markers to collector history. Standard
streams have no marker-delete operation, so removal in Sideband/Columba is
not implied by R3AKT deletion. Pyxis marker support is out of scope.

## Migration Note

The old verbose southbound command envelope is intentionally unsupported for REM
fanout. Receivers should not expect RCH to provide command IDs, correlations,
source metadata, timestamps, topics, `snapshot_json`, or a second encoded field
copy for REM southbound commands.

## Team Peer Directory

REM clients operating in semi-autonomous mode request their authoritative peer
directory over LXMF with `rem.registry.team_peers.list`. The request uses the
normal mission-style command envelope in `FIELD_COMMANDS` (`0x09`):

```json
{
  "command_id": "hub-directory-123",
  "command_type": "rem.registry.team_peers.list",
  "timestamp": "2026-07-16T12:00:00Z",
  "source": { "rns_identity": "<requesting REM identity>" },
  "args": {}
}
```

RCH requires the caller to have REM announce capabilities and to be linked to a
TEAM member. Version 2 returns canonical shared TEAM records, caller
memberships, and durable REM-member destinations, including members whose last
validated announce is now offline. Non-REM, unverified, banned, blackholed, and
self entries are excluded. Primary TEAM member identities and explicitly linked
client identities are both eligible. The legacy `items` array remains recent
and active only so older REM clients retain their existing behavior.

The terminal `FIELD_RESULTS` (`0x0a`) result payload is:

```json
{
  "schema_version": 2,
  "scope": "shared_teams",
  "effective_connected_mode": false,
  "teams": [
    {
      "uid": "d6b6e188b910d6bdd24d04b7a7ec5444",
      "color": "YELLOW",
      "team_name": "Yellow"
    }
  ],
  "caller_memberships": [
    {
      "team_uid": "d6b6e188b910d6bdd24d04b7a7ec5444",
      "team_member_uid": "<caller TEAM member UID>"
    }
  ],
  "members": [
    {
      "team_uid": "d6b6e188b910d6bdd24d04b7a7ec5444",
      "team_member_uid": "<peer TEAM member UID>",
      "identity": "<TEAM member identity>",
      "destination_hash": "<last validated lxmf.delivery destination>",
      "display_name": "Field Phone",
      "announce_capabilities": ["r3akt", "emergencymessages", "telemetry"],
      "client_type": "rem",
      "registered_mode": "semi_autonomous",
      "last_seen": "2026-07-16T12:00:00Z",
      "status": "offline"
    }
  ],
  "items": [
    {
      "identity": "<TEAM member identity>",
      "destination_hash": "<lxmf.delivery destination>",
      "display_name": "Field Phone",
      "announce_capabilities": ["r3akt", "emergencymessages", "telemetry"],
      "client_type": "rem",
      "registered_mode": "semi_autonomous",
      "last_seen": "2026-07-16T12:00:00Z",
      "status": "active"
    }
  ]
}
```

REM team-scoped traffic carries the canonical TEAM UID in LXMF `FIELD_GROUP`
(`0x0B`). RCH rejects unknown TEAM UIDs and callers that do not belong to the
requested TEAM. In Connected mode, RCH fanout is restricted to the validated
TEAM's durable REM destinations. Commands without `FIELD_GROUP` remain accepted
for compatibility with older REM clients.

Clients can use `r3akt_profile_rch::teams` to look up colors and UIDs or check
`is_canonical_team_uid` before sending. UID checks require an exact lowercase
wire value; color lookup accepts surrounding whitespace and ignores ASCII case.
The hub uses the same table. A team upsert with only a canonical `color` now
uses that color's canonical UID; a noncanonical explicit UID or a named custom
team remains distinct. Existing teams with previously generated UIDs are not
migrated.

`rem.registry.peers.list` remains available as the legacy unscoped REM registry
command, and `GET /api/rem/peers` remains the operator-facing HTTP registry.
