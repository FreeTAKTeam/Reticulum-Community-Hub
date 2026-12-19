# RCH v3.0.0-rc.2

RCH 3.0 Release Candidate 2 packages the Rust server, shared web interface,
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

The SDK and daemon use Fabric (formerly LXMF-rs) 0.18.0 at the v0.18.0 tag
commit `779269e06840c8fde2d3ad694891cb16132aea14`. See the
[runtime baseline](../config/lxmf-runtime-baseline.json).

## Changes since RC1

RC1 was built on Fabric 0.17.0 source
`df14417135ad7b20f19a539705594dd8122a0f89`. RC2 moves the SDK and daemon to
Fabric 0.18.0 (RCH #399), which adds:

- daemon memory fixes: heap-owner fixes and per-table byte estimates in
  `/metrics` (Fabric #794), mimalloc without transparent huge pages (Fabric #781),
  and announce packets kept on disk once saved instead of in memory (Fabric #782);
- the `serde_json` update for RUSTSEC-2026-0649, 0650 and 0659;
- restart of connectors that fail transiently during startup (Fabric #792), and
  inbound Resource fixes (Fabric #787, #788).

The daemon now keeps LXMF telemetry (field 2) as the raw packed telemeter
instead of a converted location object (Fabric #789). RCH decodes both shapes,
so map positions are unchanged, and the original sensor frame now reaches RCH
on every path. The daemon's database gains two tables; a daemon from an
earlier package ignores them.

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

RC2 is a prerelease. Full-matrix package checks do not by themselves qualify
physical radios, external Reticulum or TAK peers, native desktop interaction,
production deployments, or sustained load and long-soak operation.

## Dependency notices

The Linux desktop's Tauri/GTK stack uses `glib` 0.18.5, which has an
[unsound string-variant iterator](https://rustsec.org/advisories/RUSTSEC-2024-0429).
RCH and the locked Linux desktop dependency sources inspected for RC1 and unchanged in RC2 do not
directly reference the affected iterator; native runtime exposure has not been
fully qualified. The desktop lockfile also contains unmaintained transitive
crates.

The UI lint toolchain retains a moderate
[`glob` advisory](https://github.com/advisories/GHSA-c6wh-w8c3-cv3g) through
ESLint 8. The UI production dependency audit reports no findings; npm's
suggested lint-tool fix requires a major ESLint upgrade.
