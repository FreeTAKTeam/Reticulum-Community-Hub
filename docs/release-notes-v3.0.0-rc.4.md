# RCH v3.0.0-rc.4

RCH 3.0 Release Candidate 4 packages the Rust server, shared web interface,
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

The SDK and daemon use Fabric (formerly LXMF-rs) 0.20.0 at the v0.20.0 tag
commit `3d2d5181c81682dbea6ab347c85566b48bcad2f9`. See the
[runtime baseline](../config/lxmf-runtime-baseline.json).

## Changes since RC3

- `r3akt-rch-server` uses mimalloc instead of the system allocator. On a
  production Linux server, glibc had kept about 720 MiB of freed memory, which
  ended up in swap (#414, for #391).
- Markers go stale one day after their last change, or after `ttl_seconds` when
  it is set at creation. The web map stops drawing them; they stay stored and
  listed, and moving or renaming one brings it back (#412).
- The map toolbar has a Select mode for deleting several markers or events at
  once, including on touch screens (#411).
- Nearby events fold into a counted group on the map, coloured by the most
  severe event inside it (#410).
- Topic posts sent from the hub carry `TopicID`, so clients such as YARA file
  them under the topic (#409).
- SQLite, durable broker, async read and TAK TLS performance work (#413).
- Fabric 0.20.0 adds the network stamps that RNS 1.6.2 peers can enforce, the
  LXMF 1.3.2 stamp and cost rules, and tunnels with Python RNS 1.6.x clients.
  It also fixes a transport deadlock, duplicate receipts and leaked custody
  reservations. See the
  [Fabric 0.20.0 notes](https://github.com/FreeTAKTeam/LXMF-rs/releases/tag/v0.20.0).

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

- Existing markers that have not changed for a day disappear from the web map.
  They are still stored and listed.
- A daemon that runs a propagation node now asks for a stamp cost of 22.5 and a
  peering cost of 23.2 (before: 16 and 18), so senders and peers mine for
  longer. Set the costs in `[propagation_node]` to keep the old values.
- An unknown key in the daemon's new `[stamps]` section stops `reticulumd`. The
  section is optional; by default the daemon stamps its own traffic and accepts
  unstamped peers.
- Do not open migrated databases with older binaries. Restore the backup when
  rolling back.
- Linux servers that set `MALLOC_ARENA_MAX` as a workaround for #391 can remove
  it.

RC4 is a prerelease. Full-matrix package checks do not by themselves qualify
physical radios, external Reticulum or TAK peers, native desktop interaction,
production deployments, or sustained load and long-soak operation.

## Dependency notices

The Linux desktop's Tauri/GTK stack uses `glib` 0.18.5, which has an
[unsound string-variant iterator](https://rustsec.org/advisories/RUSTSEC-2024-0429).
RCH and the locked Linux desktop dependency sources inspected for RC1 and unchanged in RC4 do not
directly reference the affected iterator; native runtime exposure has not been
fully qualified. The desktop lockfile also contains unmaintained transitive
crates.

The UI lint toolchain retains a moderate
[`glob` advisory](https://github.com/advisories/GHSA-c6wh-w8c3-cv3g) through
ESLint 8. The UI production dependency audit reports no findings; npm's
suggested lint-tool fix requires a major ESLint upgrade.
