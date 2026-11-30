#!/usr/bin/env bash
# Rebuild the RCH UI dependency graph, DSM and report-only validation (#382).
# Usage: tools/architecture/ui-baseline.sh <out-dir> [repo-root]
# Needs archgraph 0.1.0 (https://github.com/FreeTAKTeam/archgraph) on PATH or in $ARCHGRAPH,
# and ui/node_modules (`npm --prefix ui ci`) for the extractor's typescript and vue/compiler-sfc.
set -euo pipefail

out="${1:?usage: ui-baseline.sh <out-dir> [repo-root]}"
here="$(cd "$(dirname "$0")" && pwd)"
root="${2:-$here/../..}"
archgraph="${ARCHGRAPH:-archgraph}"
policy="$here/../../docs/architecture/ui-dependency-baseline/rch-ui.policy.json"
sources=(--source ui/src --test-source ui/tests --test-source ui/e2e)

mkdir -p "$out"
node "$here/ts-import-graph.mjs" --root "$root" "${sources[@]}" --out "$out/graph.json"
"$archgraph" analyze --graph "$out/graph.json" --kinds import,type-import,dynamic-import \
  --policy "$policy" --out-dir "$out"
"$archgraph" validate --graph "$out/graph.json" --policy "$policy" --today 2026-11-28 \
  --out "$out/validation.json"

# File-level graph: cycles hidden inside one directory (no policy; layers are per directory).
mkdir -p "$out/file-level"
node "$here/ts-import-graph.mjs" --root "$root" --granularity file "${sources[@]}" \
  --out "$out/file-level/graph.json"
"$archgraph" analyze --graph "$out/file-level/graph.json" --kinds import,type-import,dynamic-import \
  --out-dir "$out/file-level"
