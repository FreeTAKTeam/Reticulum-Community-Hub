# RCH UI architecture gate (report-only)

- Tool: archgraph 0.1.0; extractor: ts-import-graph (typescript AST + @vue/compiler-sfc)
- Commit: `acc5c59fbb10b74d9835150a71fa44b8413edb74`; policy sha256 `933b5eaa9d2b24205a4fc1dc0f0fc48370120989cdcdd4da159aa1c22e1623ab`
- Graph: 11 components, 65 edges
- Outcome: **pass**. Errors 0, warnings 0, notes 0, suppressed 3, new 0

## New findings since baseline
- none

## Cyclic groups
- ui/src/api ↔ ui/src/composables ↔ ui/src/stores

## Forbidden imports (policy rules)
- none

## Layer-order findings
- none

## Documented exceptions
- cycle: ui/src/api ↔ ui/src/composables ↔ ui/src/stores. Owner RCH maintainers, expires 2027-02-28
- layer-order: `ui/src/api` → `ui/src/stores`. Owner RCH maintainers, expires 2027-02-28
- transport-not-on-store: `ui/src/api` → `ui/src/stores`. Owner RCH maintainers, expires 2027-02-28

## Unresolved imports
- Runtime: 0; test-only: 0

## Baseline comparison
- New edges: 0
- Removed edges: 0
- Resolved findings: 0
