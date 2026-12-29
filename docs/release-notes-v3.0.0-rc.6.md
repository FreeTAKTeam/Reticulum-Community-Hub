# RCH v3.0.0-rc.6

RCH 3.0 Release Candidate 6 packages the Rust server, shared web interface,
Tauri desktop shell, and separate TAK service for integration and evaluation.
The Python 2.9.x maintenance line remains on `rch-python`.

## Packages

- Server archives for Windows x64, macOS x64, macOS arm64, Linux AMD64,
  and Linux Raspberry Pi 64. The Raspberry Pi build uses Ubuntu 22.04 ARM.
- A Debian/Ubuntu AMD64 server installer.
- Windows x64 NSIS and Linux x64 AppImage desktop packages. The AppImage is
  built on Ubuntu 22.04.

Each package is accompanied by a SHA-256 checksum. Server archives and the
Debian package include the UI, RCH server, TAK service, and matching ZeroMQ
`reticulumd`. Desktop packages include the same service sidecars. The TAK
service is not started automatically by the desktop shell.

The SDK and daemon use Fabric (formerly LXMF-rs) 0.23.0 at the v0.23.0 tag
commit `de0d7cf767086aa4515390f24f97613db112078d`. See the
[runtime baseline](../config/lxmf-runtime-baseline.json).

## Changes since RC5

**Picture privacy**

- The position of a picture marker no longer reaches TAK. RC5 could still send
  it in two cases: when the hub had changed the marker before RC5, and when a
  drone sent sensor readings for its own picture marker (#445).
- When the hub starts, it deletes the telemetry that older versions stored for
  picture markers. Each item of `GET /Sensors` has a new field `teamOnly`, and
  the TAK service leaves out the items where it is true (#445).

**Live video**

- Anyone in a team can send video from a phone or drone app. No grant is needed
  first. An operator can revoke that for a person or for one device under
  **Files > Video control > Videos from REM**, and a live video of theirs then
  ends within seconds (#441).

**Web interface**

- Day mode, under **Configure > Config > Style**: Follow system (the default),
  Day or Night. The choice is kept in the browser, for that device only (#442).
- **Delete** works again after selecting several events on the map. The toolbar
  covered part of the selection bar (#444).

**MECP messages**

- A message with a private-use `U` code or an unknown category is no longer
  rejected. Before, one such code also lost the severity and the other codes of
  the message (#443).
- More MECP codes have a label, and the mission log shows every code of a message
  (#443).
- The hub decodes MECP with the same Rust crate as REM. It passes all 167 cases
  of the MECP v1.6.1 conformance suite; RCH's own decoder failed 66 of the 162 in
  v1.6.0 (#448).

**File downloads**

- A phone whose clock is up to 60 seconds ahead of the hub's can download files.
  With RC5, being about a second ahead was enough to make every download fail
  ([Fabric #899](https://github.com/FreeTAKTeam/LXMF-rs/pull/899)).

**Message delivery**

- A message that was refused because the recipient's connection had just dropped
  is sent again when the recipient reconnects. Before, it could stay stuck.
- A hub that uses its own propagation node no longer refuses its own messages
  with `invalid propagation stamp`.
- See the notes of Fabric
  [0.22.0](https://github.com/FreeTAKTeam/LXMF-rs/releases/tag/v0.22.0) and
  [0.23.0](https://github.com/FreeTAKTeam/LXMF-rs/releases/tag/v0.23.0).

## Included capabilities

RCH provides LXMF messaging and topics, durable history and delivery recovery,
telemetry and a live map, missions and teams, checklists, emergency action
messages, file exchange, REST and WebSocket APIs, and an optional TAK connector.
The map receives marker-change signals with a periodic fallback for older
servers. See the [project overview](../README.md) for more information.

## Upgrade and qualification

Stop writers and take consistent backups of configuration, databases,
identities, and attachments before upgrading. Keep the server and daemon from
the same package or pinned revision. The Debian installer preserves operator
configuration and does not automatically start services; see the
[packaging instructions](../packaging/README.md) for setup and rollback.
Reload open web-map tabs after upgrading.

Behaviour that changes on upgrade:

- Update and restart the hub and the TAK service together. An older TAK service
  ignores `teamOnly` and still sends the sensor readings of picture markers.
- The first start deletes the stored telemetry of picture markers. TAK clients
  keep the positions that they already received.
- On a hub with video configured, every client in a team may send video,
  including those that never got the right. A denial set before the upgrade
  still applies.
- The web interface follows the light or dark setting of the operating system.
  Choose Night to keep the look of RC5.
- The daemon's propagation node asks for no proof of work unless `stamp_cost` is
  set in `[propagation_node]` of its configuration, so any sender can store
  messages there. Its storage limits still apply. Set `stamp_cost = 22.5` to keep
  the cost of RC5.
- API clients: the `mecp` object keeps its shape, but some values follow the MECP
  specification now. `references` holds at most one tag, in lower case. The first
  valid value of a kind counts, not the last. A callsign with a hyphen stays in
  the text, and a code in lower case is not a code.
- From RC5 there is no database migration. From RC4 or older, the first start
  migrates the database to schema 12; read the
  [RC5 upgrade notes](release-notes-v3.0.0-rc.5.md#upgrade-and-qualification)
  first.
- Do not open migrated databases with older binaries. Restore the backup when
  rolling back.

## Known limits

- A phone whose clock is behind the hub's can't download files right after the
  hub restarts, for as many seconds as it is behind.
- An MECP message with more than one line isn't valid MECP. It keeps its severity
  and codes and gets a warning.
- Renaming a picture marker on the hub can still send its new name to TAK as a
  chat line. It holds no position.
- Day mode was not checked in the desktop app.

RC6 is a prerelease. Full-matrix package checks do not by themselves qualify
physical radios, external Reticulum or TAK peers, native desktop interaction,
production deployments, or sustained load and long-soak operation.

## Dependency notices

The Linux desktop's Tauri/GTK stack uses `glib` 0.18.5, which has an
[unsound string-variant iterator](https://rustsec.org/advisories/RUSTSEC-2024-0429).
RCH and the locked Linux desktop dependency sources inspected for RC1 and unchanged in RC6 do not
directly reference the affected iterator; native runtime exposure has not been
fully qualified. The desktop lockfile also contains unmaintained transitive
crates.

The UI unit tests use `jsdom`, which brings in a `parse5` version with a
[denial-of-service advisory](https://github.com/advisories/GHSA-wp8c-jm64-5g84)
rated high. It is a development dependency and is not in the packages; npm's
suggested fix requires a major `jsdom` upgrade. The UI production dependency
audit reports no findings.
