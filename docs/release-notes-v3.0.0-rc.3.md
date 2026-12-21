# RCH v3.0.0-rc.3

RCH 3.0 Release Candidate 3 packages the Rust server, shared web interface,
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

The SDK and daemon use Fabric (formerly LXMF-rs) 0.19.0 at the v0.19.0 tag
commit `637763c4a56a61893fe4765a5cafca523549e8a2`. See the
[runtime baseline](../config/lxmf-runtime-baseline.json).

## Changes since RC2

- Topics as channels: messages relayed to a topic carry `TopicID` and the
  original sender, and members can leave a topic, so plain LXMF clients such as
  YARA can follow topics (#405).
- Atomic server endpoints: zone and client reconciliation (#403), and rights
  matrix batch apply and task-assignment provisioning in one SQLite transaction
  (#406).
- Zone area and centroid are computed by `r3akt-map-core` on the server and
  returned by `GET /api/zones` (#404).
- Security hardening from the pre-release review of #401 to #406: batch rights
  scope, asset write authorization, 404 fallbacks and zone metrics (#407).
- Web interface refactoring with no intended behaviour change (#401, #402,
  #403).
- Fabric 0.19.0 adds RNS 1.6.1 network stamps on announces, path requests and
  Link requests, with `reticulumd` stamping its own announces by default, and
  drains announce queues at the configured rate (Fabric #801 to #807, #811).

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

RC3 is a prerelease. Full-matrix package checks do not by themselves qualify
physical radios, external Reticulum or TAK peers, native desktop interaction,
production deployments, or sustained load and long-soak operation.

## Dependency notices

The Linux desktop's Tauri/GTK stack uses `glib` 0.18.5, which has an
[unsound string-variant iterator](https://rustsec.org/advisories/RUSTSEC-2024-0429).
RCH and the locked Linux desktop dependency sources inspected for RC1 and unchanged in RC3 do not
directly reference the affected iterator; native runtime exposure has not been
fully qualified. The desktop lockfile also contains unmaintained transitive
crates.

The UI lint toolchain retains a moderate
[`glob` advisory](https://github.com/advisories/GHSA-c6wh-w8c3-cv3g) through
ESLint 8. The UI production dependency audit reports no findings; npm's
suggested lint-tool fix requires a major ESLint upgrade.
