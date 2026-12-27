# RCH v3.0.0-rc.5

RCH 3.0 Release Candidate 5 packages the Rust server, shared web interface,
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

The SDK and daemon use Fabric (formerly LXMF-rs) 0.21.0 at the v0.21.0 tag
commit `63bb68eb7ce9ceff42873f16c026a32b4b2a8ca6`. See the
[runtime baseline](../config/lxmf-runtime-baseline.json).

## Changes since RC4

**Reliability and speed**

- The hub keeps taking in messages as its database grows. RC4 could stop
  answering every LXMF command once the database passed about 430 MiB (#428).
- Identities not heard for 30 days are removed, a few with each announce page.
  Until now the directory only grew (#428).
- Telemetry requests no longer hold the database for up to 50 seconds on a hub
  with many identities (#429).
- SQLite connections are reused, database work runs off the async threads, and
  a queued message is saved together with its event (#437).
- Identity search is faster on large directories. On a copy of a production
  database with 217,129 identities, a search takes about 80 ms instead of
  1.4 s (#437, #438).

**Live video (#417 to #421, #424)**

- With a MediaMTX server, the hub registers video streams, tells a stream's team
  when it starts and ends, and shows all live videos on a wall under
  **Files > Videos**. Video is off until `RCH_VIDEO_API_URL` is set.
- Phones can list, watch and send videos over LXMF. Sending needs the new right
  `mission.video.publish`, which nobody has at first.

**Markers and web interface**

- A picture marker and its picture go only to the team that got them, also in
  the Library (#426, #427).
- Answers to a picture request name the picture, so REM shows them (#425).
- The side menu starts closed on screens up to 720 pixels wide (#422).

**Fabric 0.21.0**

- A closed Link no longer encrypts data with an all-zero key. Releases with
  Fabric 0.20.0 or older are affected, so upgrading is recommended.
- A client that stops reading no longer blocks the whole hub.
- Clients connected to the hub over TCP get each relayed announce once, not
  twice.
- Lookups through the hub wait for their turn instead of being dropped, and a
  restarted node is found again in 1 to 3 seconds instead of about 34.
- See the
  [Fabric 0.21.0 notes](https://github.com/FreeTAKTeam/LXMF-rs/releases/tag/v0.21.0).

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

- The first start migrates the database to schema 12 and keeps a copy beside it,
  named `.pre-migration-v12.bak`. Leave free disk space of 1.5 times the size of
  the database, and expect the first start to take longer.
- Identities not heard for 30 days leave the directory. They come back when they
  announce again.
- Picture markers of other teams disappear from a client's list. A picture stored
  without a known team or writer can no longer be read over LXMF.
- Do not open migrated databases with older binaries. Restore the backup when
  rolling back.

RC5 is a prerelease. Full-matrix package checks do not by themselves qualify
physical radios, external Reticulum or TAK peers, native desktop interaction,
production deployments, or sustained load and long-soak operation.

## Dependency notices

The Linux desktop's Tauri/GTK stack uses `glib` 0.18.5, which has an
[unsound string-variant iterator](https://rustsec.org/advisories/RUSTSEC-2024-0429).
RCH and the locked Linux desktop dependency sources inspected for RC1 and unchanged in RC5 do not
directly reference the affected iterator; native runtime exposure has not been
fully qualified. The desktop lockfile also contains unmaintained transitive
crates.

The UI lint toolchain retains a moderate
[`glob` advisory](https://github.com/advisories/GHSA-c6wh-w8c3-cv3g) through
ESLint 8. The UI production dependency audit reports no findings; npm's
suggested lint-tool fix requires a major ESLint upgrade.
