# RCH UI dependency baseline and module boundary policy

Verified baseline for the Vue/TypeScript UI in `ui/` (#382, UI Architecture 1/5).
Source assessment: FreeTAKTeam/R3AKT `docs/architecture/assessment-2026-11-28`.
The tooling is ported from REM (`reticulum_mobile_emergency_management`, #386).
Report-only: nothing here gates CI. The gate is #386 (UI Architecture 5/5).

## Contents

| Path | What |
| --- | --- |
| `rch-ui.policy.json` | Proposed module policy (`archgraph/policy/v1`), reviewed against `FRONTEND_ENGINEERING_PRINCIPLES.md` |
| `before/` | Pinned baseline at revision `ad2e2e0a80e171a3fc195aea96b6b195803cd5da` (main, clean tree) |
| `before/graph.json` | Directory-level graph (`archgraph/graph/v1`), every edge with file:line evidence |
| `before/dsm.csv`, `dsm-reordered.csv`, `components.csv`, `groups.csv` | archgraph `analyze` output: DSM sorted by id, DSM providers-first with cycles as blocks, fan-in/out, per-layer cohesion/coupling with denominators |
| `before/validation.json` | archgraph `validate` report: findings with evidence, input SHA-256 |
| `before/file-level/graph.json`, `file-level/components.csv` | File-level graph (`--granularity file`) and its fan-in/out |
| `../../../tools/architecture/ts-import-graph.mjs` | Parser-backed extractor; fixtures in `ts-import-graph.test.mjs` |
| `../../../tools/architecture/ui-baseline.sh` | Reproduces one output directory |

## Reproduce

Needs [archgraph](https://github.com/FreeTAKTeam/archgraph) 0.1.0 (tag `v0.1.0`) and
`npm --prefix ui ci`. The extractor loads the UI's locked `typescript` and
`vue/compiler-sfc` from `ui/node_modules`; no dependency was added.

```bash
git worktree add --detach /tmp/rch-pin ad2e2e0a80e171a3fc195aea96b6b195803cd5da
ln -s "$PWD/ui/node_modules" /tmp/rch-pin/ui/node_modules   # or npm --prefix /tmp/rch-pin/ui ci
ARCHGRAPH=archgraph tools/architecture/ui-baseline.sh /tmp/rch-before /tmp/rch-pin
node --test tools/architecture/ts-import-graph.test.mjs     # parser fixtures
```

The extraction command inside the script is:

```bash
node tools/architecture/ts-import-graph.mjs --root <repo> --source ui/src \
  --test-source ui/tests --test-source ui/e2e [--granularity file] --out graph.json
archgraph analyze --graph graph.json --kinds import,type-import,dynamic-import --policy rch-ui.policy.json --out-dir <out>
archgraph validate --graph graph.json --policy rch-ui.policy.json --today 2026-11-28 --out validation.json
```

`--today 2026-11-28` is fixed so exception expiry is deterministic.

## Extraction

- **Parser:** each `.ts/.js/.mjs` file, and both `<script>` blocks of each `.vue` file
  (`vue/compiler-sfc`), is parsed with the TypeScript compiler API. Imports inside comments,
  strings and templates are ignored by construction.
- **Edge kinds:** `import` (runtime, including side-effect imports and `export … from`),
  `type-import` (`import type`, `export type`, named bindings that are all `type`, and
  `import("x").T` type nodes), `dynamic-import` (`import("literal")`). `*.test.*`/`*.spec.*`
  files and the `ui/tests`, `ui/e2e` trees give `test-*` kinds, which are outside the policy scope.
- **Aliases:** none. `ui/vite.config.ts` and `ui/tsconfig.json` declare no path aliases and no
  `@/` or `~` specifier occurs; the fixtures still cover `--alias` resolution and the
  "unconfigured alias" report.
- **Granularity:** a component is a source directory plus its first sub-directory
  (`ui/src/components`); files directly in `ui/src` (`App.vue`, `main.ts`) form the
  `ui/src` component. `components/map` is part of `components`.
- **Fixtures** (`ts-import-graph.test.mjs`, 4 tests, pass): imports in line/block comments,
  strings and template literals ignored; `import type`, all-`type` named bindings, mixed
  bindings, `export type … from`, side-effect, `import("x").T`, literal and computed dynamic
  imports; both Vue `<script>` blocks with file line numbers and template text ignored;
  alias resolution, unresolved targets, asset imports, test edge kinds, file granularity.

## Denominator and coverage (pinned revision)

- 263 files in scope: 224 under `ui/src` (201 source + 23 `*.spec.*`), 37 in `ui/tests`,
  2 in `ui/e2e`. Not analysed: `ui/*.config.*` tool configs, `ui/src/assets` CSS/JSON.
- 11 directory components: the 9 `ui/src` components plus `ui/tests` and `ui/e2e`, which have
  only test edges. Density denominator n(n−1) = 110.
- 549 runtime cross-component import statements over 30 pairs; 83 test import statements add
  6 pairs (36 with tests).
- 197 intra-component imports and 5 asset imports are not DSM edges; 404 third-party import
  statements to 11 packages are not modelled (listed in `graph.json` → `source.limitations`).
- **Unresolved: 0.** **Dynamic imports:** 36, all literal, all in `ui/src/router/index.ts`
  (lazy route pages); none computed.

## Results

| Graph | Components | Pairs | Density | Levels | Cycles (members) | Findings |
| --- | --- | --- | --- | --- | --- | --- |
| Directory, policy kinds | 11 | 30 | 30/110 = 0.273 | 6 | 1 (4) | 1 error (cycle), 3 warnings |
| Directory, runtime only (`import,dynamic-import`) | 11 | 29 | 29/110 = 0.264 | 6 | 1 (4) | — |
| File, policy kinds | 263 | 594 | 594/68906 = 0.0086 | 11 | 1 (2) | — |
| File, runtime only | 263 | 539 | 539/68906 = 0.0078 | 11 | 0 | — |

Highest fan-in `ui/src/api` (7); highest fan-out `ui/src/pages` (6).

### DSM (`before/dsm-reordered.csv`, row depends on column)

| | types | api | composables | stores | utils | components | pages | router | ui/src |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| **types** | | | | | | | | | |
| **api** | | | | import | import | | | | |
| **composables** | type | import+type | | import | import | | | | |
| **stores** | import+type | import+type | import | | import+type | | | | |
| **utils** | | import+type | | | | | | | |
| **components** | import+type | import+type | import | import | import+type | | | | |
| **pages** | import+type | import+type | import | import+type | import+type | import | | | |
| **router** | import | import+type | | import | | | dynamic | | |
| **ui/src** | | import | | import | | import | | import | |

`ui/tests` and `ui/e2e` have no runtime edges (empty rows/columns omitted).

### Confirmation of the original numbers

The original extractor (R3AKT `scripts/architecture/ts_import_graph.py`) was regex-based.
The parser reproduces it **exactly**: 11 components, 30 runtime pairs, 27.3% density,
36 pairs with tests, one 4-member SCC `api`/`composables`/`stores`/`utils`, 1 cycle error and
3 warnings, and the same 197/404/5 non-modelled counts. `before/dsm.csv` is byte-identical
(after sorting) to R3AKT `rch/ui-dsm.csv`, edge-kind labels included: unlike REM, no RCH
import was misread by the regex.

## Cycles

### Directory SCC `api` ↔ `composables` ↔ `stores` ↔ `utils`: confirmed, runtime

It persists with runtime kinds only. The upward edges that close it:

| Edge | Kind | Evidence |
| --- | --- | --- |
| `api → stores` | runtime | `api/client.ts:1`, `api/ws.ts:2` import `useConnectionStore` from `stores/connection` |
| `utils → api` | runtime | `utils/checklist-create.ts:1` imports `endpoints` from `api/endpoints` |
| `utils → api` | type-only | `utils/event-feed.ts:1`, `event-presentation.ts:1`, `markers.ts:3`, `reticulum-interface-schema.ts:1`, `telemetry-icons.ts:1`, `telemetry.ts:1` import types from `api/types` |

With the downward edges `stores → api`, `composables → api`, `api → utils`
(`api/client.ts:3`, `api/ws.ts:3` → `utils/transport-security`) and the same-layer
`stores ↔ composables` (15 stores import `composables/useBackendScope`; `composables → stores`),
these form the SCC. Because the policy counts type-only edges, removing both runtime
back-edges still leaves `api → utils → api` through `api/types` until those types move down.

### File-level cycles

Exactly one, and it is a **type-only artifact**; there are **0 runtime file cycles**:

| Edge | Kind | Evidence |
| --- | --- | --- |
| `utils/event-map.ts → utils/mecp-category-icons.ts` | runtime | `event-map.ts:2` imports `eventIconId` |
| `utils/mecp-category-icons.ts → utils/event-map.ts` | type-only | `mecp-category-icons.ts:1` imports `type MapEventSeverity` |

The directory SCC is therefore module placement (ownership), not code that imports itself back.

## Module policy (proposed, needs owner approval)

Reviewed from `FRONTEND_ENGINEERING_PRINCIPLES.md` (sections 1–3, 5 and the RCH appendix),
not fitted to the graph. Layers, lowest first; a module may depend on its own layer or lower:

| Layer | Members | Owns (principles section 1) |
| --- | --- | --- |
| `types` | `ui/src/types` | Shared contracts; depends on nothing in the app (`types-are-leaf`, error) |
| `utils` | `ui/src/utils` | Pure presentation helpers: formatting, display mapping, input checks. No transport calls |
| `transport` | `ui/src/api` | HTTP/WebSocket clients, endpoints, response decoding. Must not import a store (`transport-not-on-store`, section 3) |
| `state` | `ui/src/stores`, `ui/src/composables` | Interaction sequencing, loading/error state, draft lifecycle; no business rules |
| `presentation` | `ui/src/components`, `ui/src/pages` | Rendering, layout, form drafts |
| `app-shell` | `ui/src/router`, `ui/src` | `App.vue`, `main.ts`, routes. Only the router reaches pages (`pages-only-from-router`, error, section 2) |

- **Layer order** stays a warning, as in the assessment, until #383/#384 resolve the findings.
  Type-only edges count, as in REM: an upward type import still couples a lower module to a
  higher module's contract.
- **Cycles:** error. **Test code** (`test-*` kinds) may import any layer.
- `types-are-leaf` and `pages-only-from-router` are new relative to the assessment policy and
  have 0 findings at the pin. Exceptions: none.

## Findings, classified

| Finding | Edges | Class | Next step |
| --- | --- | --- | --- |
| `transport-not-on-store` + `layer-order` `api → stores` | `api/client.ts:1`, `api/ws.ts:2` (runtime) | Generic UI debt, named in the principles appendix | Supply connection/auth state through the client boundary (#383/#384) |
| `layer-order` `utils → api` | `utils/checklist-create.ts:1` (runtime) | Generic UI debt: an endpoint-building helper in `utils` | Move it next to the API adapter or a composable |
| `layer-order` `utils → api` | 6 `utils/*` → `api/types` (type-only) | Type-only artifact: shared types owned by the transport module | Move the shared types to `ui/src/types` |
| `cycle` api/composables/stores/utils | the three rows above | Generic UI debt (follows from them) | Resolved when they are |
| File cycle `event-map.ts` ↔ `mecp-category-icons.ts` | type-only back-edge | Type-only artifact | Move `MapEventSeverity` to the lower module or `types` |
| Pages/components import `api` directly (31 + 8 runtime statements) | allowed by layer order | Out of scope here; principles section 3 asks to keep raw endpoint calls out of views | Review in #383 with the page slices |
| Large pages (`MissionsLegacyPage.vue`, `WebMapPage.vue`, `ChecklistsPage.vue`) | — | Out of scope (size, not dependency direction) | — |

## Known limitations

- `require()`, CSS `@import`, and `<style>`/`<template>` asset references are not read.
- Edges are direct; transitive reachability is not checked.
- archgraph allow rules match a pair if *any* of its kinds match, so type-only edges on a pair
  that also carries runtime edges cannot be allowed separately.
