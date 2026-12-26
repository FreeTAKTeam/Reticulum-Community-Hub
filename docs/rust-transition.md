# RCH Rust Transition

Marker fanout includes eligible offline roster clients and uses durable direct
submission with propagation fallback. Announce age does not remove marker
recipients; pause, text-only, ban/blackhole and outbound allowlist policies still
apply. Daemon discovery is reconciled through bounded latest-per-peer ZeroMQ
pages, replayed after restart and swept again after completion. This requires a
daemon supporting `latest_per_peer_v1`; an older daemon reports a lane error
instead of silently falling back to the lossy latest-32 announce window.

`main` is the Rust edition of Reticulum Community Hub. The Python
implementation at release `2.9.6` is preserved on `rch-python` for long-term
maintenance.

## Branches

- `main`: GitHub default branch and the Rust R3AKT/RCH workspace. Rust
  releases are cut from `main`.
- `rch-python`: Python RCH maintenance branch created from the pre-Rust `main`
  at `a520574ecbc243841a1a215b616b6792452de2a1`.
- `ui-shared`: canonical Vue web UI source shared by Python maintenance and
  Rust product work.
- `rust-next`: historical Rust staging branch used before the default-branch
  cutover. It is no longer updated; do not target it with new work.

## Rust Public Surface

- `r3akt-rch-server`: UI-facing and northbound backend replacement.
- `r3akt-rch-core`: RCH domain model, persistence, mission/checklist/topic
  behavior, and Python-compatible response shaping.
- `r3akt-transport-rns`: LXMF-rs and `reticulumd` adapter boundary.
- `r3akt-map-core`: shared marker and Telemeter telemetry library consumed by
  RCH and REM; see [its README](../crates/r3akt-map-core/README.md).
- `r3akt-tak-connector`: separately deployable TAK connector service boundary.
  `r3akt-tak-service` uses RCH northbound HTTP routes for RCH-to-TAK and
  TAK-to-RCH CoT exchange; TAK socket lifecycle is not part of
  `r3akt-rch-server`.

Numeric Sideband/Columba collector requests and their topic authorization,
persistence and wire-response contract are documented in
[Telemetry collector compatibility](telemetry-collector-compatibility.md).
Older decoded-only snapshots require a fresh packed upload before they can be
served. Live application acceptance remains tracked in issues #258 and #260.

### Dashboard metrics (Rust-only)

Two additive routes feed the dashboard and have no Python 2.9.x equivalent;
the shared UI treats a 404 as "not reported by this server":

- `GET /Status/Cpu` returns the last ten minutes of machine CPU (and the
  server process normalised to the machine) sampled every five seconds by
  `spawn_cpu_sampler`. The ring is in memory and starts empty after a restart.
- `GET /Chat/Traffic?range=1h|24h|7d` returns messages received and sent by
  the hub per 1-minute, 15-minute or 1-hour bucket, counted from durable
  `rch_messages` history (`failed` is the subset of `sent` whose delivery
  failed). Without SQLite it counts the resident message window.

## Release Gates

Before switching the GitHub default branch to Rust, the branch must pass:

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo test -p r3akt-rch-server
cargo test -p r3akt-rch-core
cargo test -p r3akt-transport-rns
cargo test -p r3akt-tak-connector
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps
cargo audit --deny warnings
npm --prefix ui run typecheck
```

The live smoke test should start `r3akt-rch-server` with a temporary SQLite
database and validate `/Status`, `/openapi.json`, `/Help`, `/api/v1/app/info`,
and at least one topic/chat/checklist/mission flow.

GitHub PR quality control is handled by
`.github/workflows/rust-pr-quality.yml`. The workflow uses Rust 1.99.1 for quality gates and Rust 1.89 for the
locked workspace minimum-version check, matching the paired LXMF-rs 0.16.1
and rusqlite 0.41.1 dependencies. It exposes separate required checks for formatting, clippy with
`-D warnings`, MSRV and denied-warning rustdoc, locked workspace tests, UI
lint/type-check/tests/build, release server/TAK-service builds, and
`cargo audit`.

The Python parity plus Rust capability gate is tracked in
`docs/release-contract-matrix.json` and generated with
`scripts/python-rust-parity.ps1`. The matrix separates Python-compatible
contracts from Rust-only required improvements such as REM compatibility,
LXMF-rs/`reticulumd` runtime behavior, install-over-Python migration, Tauri
sidecars, and the standalone TAK service. Rust release readiness requires no
unwaived Python-visible regressions and green evidence for Rust additive
capabilities.

## Packaging

- Initial alpha server gates are built from `r3akt-rch-server` and still use
  `scripts/release-readiness.ps1 -ServerOnlyAlpha`.
- Full GitHub release packaging is handled by
  `.github/workflows/rust-release.yml`. It builds Windows x64, macOS x64,
  macOS arm64, Linux AMD64, and Linux Raspberry Pi 64 server archives
  containing `r3akt-rch-server`, `r3akt-tak-service`, the shared UI bundle,
  service helpers, templates, and checksums. Server archive filenames include
  the resolved release version from the GitHub release tag or
  manual workflow input, and `release-manifest.json` records that version with
  the Git ref and commit SHA used for the build.
  Linux AMD64 server testing candidates can select `linux_amd64_only` on a
  manual run or the release-body marker documented in `packaging/README.md`.
  This retains the complete server payload and skips other package jobs.
  Publishing a release triggers its asset build; a tag push alone does not.
- Desktop packages are built from `apps/rch-desktop` with Tauri. The app loads
  the shared Vue UI and starts `r3akt-rch-server` as a managed sidecar on
  `127.0.0.1:8000`; CI currently emits Windows x64 NSIS and Linux x64 AppImage
  artifacts. The AppImage and Raspberry Pi 64 server builds use Ubuntu 22.04
  as their glibc baseline.
- Python `2.9.x` keeps its existing Electron package on `rch-python`; Electron
  is not part of the Rust product line.

## Current Validation Snapshot

The dated evidence below is historical. The preview.12 testing candidate pairs
RCH with the issue #241 daemon fixes; see its
[release notes](release-notes-v3.0.0-preview.12.md) and
[sustained-runtime evidence](issue-241-sustained-polling.md). Preview.11's gates
and artifact evidence remain in
[`stabilization-v3.0.0-preview.11.md`](stabilization-v3.0.0-preview.11.md).
The [preview.10 report](stabilization-v3.0.0-preview.10.md) records the earlier release.

Validated during the root Rust import and refreshed on 2026-05-11:

- `cargo fmt --all -- --check`: passed.
- `cargo clippy --workspace --all-targets -- -D warnings`: passed.
- `cargo test -p r3akt-rch-core`: passed.
- `cargo test -p r3akt-transport-rns`: passed.
- `cargo test -p r3akt-tak-connector`: passed.
- Local TAK bidirectional TCP loopback validation: passed for
  `r3akt-tak-connector tak_tcp_loopback_validates_bidirectional_cot_workflow`,
  covering outbound keepalive send and inbound parsed CoT receive in one local
  workflow.
- TAK Protocol v1 payload validation: passed for
  `r3akt-tak-connector tak_proto_tcp_sender_pushes_stream_framed_protobuf_payload`,
  proving `TAK_PROTO>0` emits stream-framed protobuf payloads instead of XML
  while `COT_URL` remains the transport selector.
- Standalone TAK service bridge validation: passed for
  `r3akt-tak-service service_bridges_rch_telemetry_and_chat_to_tak_cot_socket`
  and `service_bridges_inbound_tak_cot_to_rch_marker_route`, proving the
  separate process boundary uses RCH northbound HTTP for both CoT directions in
  local loopback coverage.
- `cargo test -p r3akt-rch-server`: passed, including the server library,
  gateway binary, `release_major_functionality`, and SAR HTTP seeder suites;
  the server library now includes 213 tests.
- `cargo test --workspace`: passed across all Rust crates and examples.
- `cargo build --release -p r3akt-rch-server`: passed for the deployable
  server binary.
- `.\scripts\release-readiness.ps1 -PlanOnly`: passed, proving the committed
  release gate runner expands the local and optional live checks without running
  external infrastructure.
- `.\scripts\release-readiness.ps1 -ServerOnlyAlpha -SkipClippy
  -SkipWorkspaceTests`: passed, covering Rust format, the
  `r3akt-rch-server` release binary, and the release HTTP smoke with mandatory
  ZeroMQ SDK endpoints configured.
- `.github/workflows/rust.yml`: now invokes the committed release gate runner
  with `-ServerOnlyAlpha`; Tauri desktop bundling is outside the initial alpha
  release workflow.
- The `Rust workspace` CI run `26696071362` passed on commit
  `8dc69773af38ced251138c007c6f0bdc9543ea02`, proving the committed
  `ServerOnlyAlpha` verifier on Rust 1.85 for the current staging branch.
- The `Build Rust Release Packages` CI run `26696071364` passed on the same
  commit, producing Windows/Linux server archives plus Windows NSIS and Linux
  AppImage desktop artifacts. Downloaded artifacts verified against their
  sidecar SHA-256 files, and both server archive manifests record
  `release_version=rust-next`, `git_ref=rust-next`, and the same commit SHA.
- `npm ci`, `npm audit --audit-level=moderate`, `npm run lint`,
  `npm run test`, and `npm run build` in `ui/`: passed, including zero audited
  UI vulnerabilities after the lockfile refresh and 23 Vitest files / 70 tests.
- `npm run build` in `apps/rch-desktop/`: passed, including shared UI build,
  Tauri sidecar preparation, optimized desktop build, and Windows x64 NSIS
  installer generation for `RCH Desktop_3.0.0-preview.7_x64-setup.exe`.
- Release-binary smoke test with a temporary SQLite database: passed for
  `/Status`, `/openapi.json`, `/Help`, `/api/v1/app/info`, topic creation/list,
  chat creation/list, checklist template creation, mission creation/list, and
  offline checklist creation/list.
- Repeatable local three-node `reticulumd.exe` receipt/fanout/ZeroMQ event
  validation: `scripts/local-reticulum-live-gate.ps1 -IncludeZmqEventPoll
  -DiscoverySettleSeconds 10 -ReceiptPollAttempts 180` passed on 2026-05-30.
  The refreshed gate runs both `r3akt-rch-server` live Reticulum receipt/fanout
  tests through the outbound worker path, then validates `sdk_poll_events_v2`
  over the LXMF-rs ZeroMQ RPC loop.
- Local daemon-involved ZeroMQ load validation is available through
  `scripts/local-reticulum-live-gate.ps1 -ZmqLoadOnly -LoadMessages <count>`.
  It sends chunked `sdk_send_batch_v2` requests from one local daemon to local
  receiver daemons and verifies receiver-side `sdk_poll_events_v2` inbound
  events. The default 500-message run passed on 2026-06-22 with 500 accepted
  and 500 received, balanced across two local receiver daemons; larger
  `-LoadMessages` values remain useful explicit saturation tests for the
  daemon/network delivery layer. A 1,000-message saturation run across four
  receiver daemons also passed on 2026-06-22 with 1,000 accepted and 1,000
  received.
- The daemon-side scalability fix is a persistent bounded delivery scheduler in
  `reticulumd`: accepted messages enter one runtime-backed queue, direct links
  are reused instead of reset per message, per-peer delivery defaults to ordered
  single in-flight work, and burst receipt events are drained without one wakeup
  per receipt. Inspect `delivery_pipeline` in `daemon_status_ex`,
  `sdk_snapshot_v2`, or `sdk_status_v2` while running the load gate.
- Controlled external RMAP Reticulum validation: the same script passed on
  2026-05-11 with `-ExternalConfigPath` pointing at the local RMAP testnet
  config, using three temporary controlled identities connected through public
  TCP hubs and delivering direct receipt plus two-recipient fanout.
- Local two-daemon `reticulumd.exe` receipt validation: passed for
  `r3akt-rch-server live_reticulumd_direct_send_receipt_is_delivered_when_configured`,
  with one local daemon sending through the Rust server to a second daemon's
  announced LXMF delivery destination and settling the direct receipt.
- Local three-daemon `reticulumd.exe` fanout validation: passed for
  `r3akt-rch-server live_reticulumd_topic_fanout_receipts_are_delivered_when_configured`,
  with one source daemon sending a topic fanout through the Rust server to two
  announced LXMF delivery destinations and settling both direct receipts.
- Live smoke test with a temporary SQLite database: passed for `/openapi.json`,
  `/Help`, `/api/v1/app/info`, authenticated `/Status`, topic creation, chat
  message creation, checklist template creation, mission creation, and offline
  checklist creation.

Release blockers cleared in the latest parity pass:

- `r3akt-rch-server` tests no longer hang in mission fanout coverage; the fake
  Reticulum RPC helper now reads one HTTP request frame instead of waiting for
  connection close.
- Voice-capable LXMF destinations remain chat destinations. Voice is treated as
  an additional feature on top of LXMF chat, not as a separate voice-only
  routing class.
- The transport crate now has ZeroMQ SDK adapter coverage for R3AKT frame
  sends, normal RCH LXMF field payload sends, batched fanout payloads, and
  inbound SDK event conversion. Server runtime southbound traffic uses the
  ZeroMQ SDK pipeline only.
- ZeroMQ is the permanent LXMF data plane for send, ordered batch acceptance,
  delivery status, and event traffic. RPC is an optional administration
  channel and must not be called from HTTP delivery or fanout hot paths.
- Outbound path resolution uses destination-keyed LXMF SDK controls. Unknown
  paths trigger daemon discovery; stored announce history never chooses routes,
  next hops, transport methods or alternate destinations. RCH retains application
  recipient selection, moderation and its pre-admission queue. The SDK owns
  admitted delivery states and transport fallback. Local receipt deadlines,
  name-based recipient merging, phone-specific destination overrides and the
  six `/internal/delivery-*` mutation callbacks have been removed without
  compatibility shims. See the
  [issue 247 validation evidence](goals/issue-247-sdk-routing/EVIDENCE.md).
- Production library dependencies use LXMF `0.16.1` from the immutable source in
  the [LXMF runtime baseline](../config/lxmf-runtime-baseline.json).
  A clean server build does not require a sibling checkout. CI and managed daemon
  builds use the same revision. The paired dependency requires Rust 1.89 or newer
  and aligns with RCH's direct rusqlite 0.41.1 dependency. See the
  [SQLite security migration](migrations/sqlite-3-54-security.md).
  The matching ZMQ-capable `reticulumd` is bundled and described by
  `config/lxmf-runtime-baseline.json`; sibling `main` is checked separately by
  the scheduled compatibility workflow. Preview.26 targets only the complete
  Linux AMD64 server package for DigitalOcean evaluation; source and package
  checks do not establish deployed delivery or a multi-hour memory plateau.
- Multi-recipient dispatch now uses `sdk_send_batch_v2` over ZeroMQ so a topic
  fanout enters `reticulumd` as one bounded batch request instead of one RPC
  call per recipient.
- `assignment_asset_link_fanout_uses_python_generic_markdown_shape` proves the
  generic LXMF fanout path for assignment asset links renders Python-style
  markdown with resolved mission, checklist task, and asset names.

## Known Parity Boundaries

The Rust edition preserves the RCH northbound contract as the compatibility
target. Remaining external validation should be tracked explicitly, especially
broader real-network Reticulum validation outside the local multi-daemon
harness. After the target TAK server was restarted on 2026-05-11, the configured
`tcp://137.184.101.250:8087` profile passed keepalive, reconnect, and
bidirectional inbound relay validation through the standalone TAK service.

Use `.\scripts\release-readiness.ps1 -ServerOnlyAlpha` for the local
server-only alpha release gate set. Use
`.\scripts\local-reticulum-live-gate.ps1 -IncludeZmqEventPoll` for the
repeatable local Reticulum direct receipt, fanout, and ZeroMQ event-poll gate.
Add `-LiveTak` and `-LiveReticulum` only when the required TAK and Reticulum
environment variables point at reachable
infrastructure. `-LiveTak` is a
send-and-receive gate and requires both `R3AKT_TAK_LIVE_COT_URL` and
`R3AKT_TAK_LIVE_INBOUND_COT_URL`. For clear TCP TAK targets without
`R3AKT_TAK_LIVE_INBOUND_EXPECT_UID`, the inbound gate identifies a receiver,
publishes a probe CoT through the outbound URL, and requires a relayed inbound
CoT response.

See `docs/release-readiness-audit.md` for the prompt-to-artifact release
checklist and the current release decision.

The [preview.22 telemetry candidate](release-notes-v3.0.0-preview.22.md) uses
the existing Linux AMD64 package workflow. It retains the preview.21 paired
SDK/daemon at `a424760137c7eaee5d5de7fb9ef2347871b85da1` and fixes #258
receive normalization without extracting the stage-B library.

## Bounded message residency and command transactions

Chat conversation scope is projected independently of transport delivery mode.
Inbound `reticulumd` chat without a node destination appears in Broadcast when
its topic is the default `direct`, or in the named conversation for an explicit
topic. Node-addressed private messages and targeted outbound relay copies retain
DM scope, so relays do not duplicate the original sender's Broadcast entry.
REST history and WebSocket updates use the same projection. This also corrects
existing `Targeted` inbound history after refresh or restart without rewriting
stored messages, scheduling sends, or changing recipient authorization.

Issues #252 and #255 use SQLite schema 6. Startup selects recent messages within
500 records, 32 MiB of estimated retained storage, and 30 minutes of persisted
activity. Publication refreshes a bounded runtime activity map; an owned worker
checks idle entries every 30 seconds and joins normal shutdown. Durable chat reads,
receipt resolution, admission reconciliation, and retries remain independent of
cache residency. `/diagnostics/runtime.message_residency` reports cache budgets,
counts, estimated bytes, durable history and active dispatch-operation counts,
cache insertions/evictions, and cumulative command rows, payload bytes and time.

Ordinary HTTP, bridge and broker mutations hydrate explicit keyed command read
sets under one immediate SQLite transaction. Existing core handlers still own
validation and event payloads. Authorization resolves against staged domain state
before the matching authority rows are loaded. Commit publishes changed rows and
tombstones; a later rejected envelope restores only its command's domain changes.
Explicit full exports and compatibility snapshot APIs remain full-state operations.

Schema 6 adds derived relationship columns and companion indexes. Migration backs
up existing databases, streams one payload at a time, and commits columns/indexes
and version together. Decode failure aborts visibly. Current record writers update
the projections in their transaction. Payload-only external writes and downgrading
to a writer that predates these indexes are unsupported; do not use raw SQLite
inserts to import records. Cache activity is preserved during projection rebuilds.

See [validation evidence](goals/bounded-persistence/EVIDENCE.md) for measured bounds
and the limits of the local fixture runs.

### Lazy identity directory

The shared UI opens the Identities directory on demand and requests a single page.
It defaults to Recently heard (24 hours), ordered by newest announce with a stable
identity tie-breaker. Joined, team-linked, REM and moderated identities remain
included when stale. All history is an explicit paginated view; announces and
moderation history are retained. Discovery/active status does not establish online
presence. Dashboard, Chat and Topics resolve only their visible identities through
bounded exact lookups rather than loading the historical directory.

Operators configure `[identity_directory]` in the server INI: `page_size` (default
50, 1–500), `recent_hours` (default 24, positive), `lookup_max_entries` (default 500,
1–10000), and `lookup_concurrency` (default 4, 1–16). Environment overrides are
`RCH_IDENTITY_PAGE_SIZE`, `RCH_IDENTITY_RECENT_HOURS`,
`RCH_IDENTITY_LOOKUP_MAX_ENTRIES`, and `RCH_IDENTITY_LOOKUP_CONCURRENCY`.
Validated settings and capability are exposed by `/api/v1/app/info`.

`/Identities` accepts additive `view=recent|all`, `search`, `identity`,
`client_type=all|rem|generic_lxmf` and `order=last_seen_desc|identity_asc` filters.
`identity` resolves a canonical identity or advertised destination. Search applies
within the selected view. Existing unpaged calls retain their array response; an
explicit `page`/`per_page` returns the existing envelope and is limited to 500
records. Legacy calls default to all history and identity ordering. Opt-in filtered
responses expose `RecentlyHeardAt` without changing the preferred announce's
metadata. SQLite schema 7 maintains scalar directory projections transactionally;
filtering, counts and ordering precede page payload decoding. The transient actual
roster contributes scalar name/voice overlays only. This work bounds request and
browser residency; the server's existing startup identity-state mirror remains.

The Python 2.9.x directory has no matching search/page capability. The shared UI
reports that directory view as unsupported when capability is absent rather than
crawling a legacy response. Ordinary client, topic and chat pages remain supported.

## Conversation history and message identity indexes

Issues #253 and #256 add SQLite schema 11. Message IDs use an ASCII `NOCASE`
unique index; keyed `ON CONFLICT` updates preserve the existing integer row ID
and payload format. Point reads and dispatch joins use the same collation.
Scoped history uses partial indexes matching broadcast, topic and inbound/outbound
direct queries. Missing owned indexes fail explicitly instead of scanning global
history. The backend remains the owner of message lifecycle and conversation scope.
History projections derive scope with the same rule as the live chat views
(`chat_message_scope`, including the #293 inbound group-traffic correction) and
incoming source from stored metadata/sender; they never infer lifecycle from presentation timestamps.

`GET /Chat/History` requires `scope=broadcast`, `scope=topic&topic_id=...`, or
`scope=dm&peer=...`. It returns `{ "Messages": [...], "NextCursor": null | "..." }`
under the same authentication boundary as existing chat routes. Direct history
selects inbound source and outbound destination for the chosen peer. Pages use
`created_ts_ms DESC, id ASC` ordering and a timestamp/integer-ID cursor. Newer
inserts and keyed delivery updates do not shift an older-page boundary. Missing
SQLite state returns an explicit unavailable response. `/Chat/Messages` keeps
its existing array and filter contract.

Migration creates a `.pre-migration-v11.bak`, detects case-insensitive duplicates,
streams projection backfill one payload at a time, and commits uniqueness,
conversation indexes and version together. Payload decode failure rolls back.
When message IDs differ only by case, the earliest row (lowest integer ID) is
kept and the others move, with their raw payloads, to
`rch_messages_identity_archive`; the schema 11 migration record names the
archived row count. No payload is discarded. Fresh and upgraded databases receive the same message indexes.

SQLite schema 12, connection reuse, commit order and measurements are described in
[SQLite persistence and concurrency](issue-430-sqlite-optimization.md).

Topic attachment detachment uses the existing topic index and bounded batches of
256 matching rows, without decoding unrelated attachments. Record writers keep
payloads and projections aligned in their existing transaction. There is no
mission field in the attachment record to project. Older payload-only writers
and downgrades are unsupported.

The shared UI's retention, age, page, suppression and overscan settings live in
[chat configuration](../ui/README.md#chat-retention-configuration). Completed
history remains durable, while the browser owns a bounded presentation window
and measured-height viewport. See [validation evidence](goals/chat-indexes/EVIDENCE.md)
for local browser and database measurements and their scope.
