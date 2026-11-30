#!/usr/bin/env bash
# Runs the locked UI check procedure and prints the evidence table rows
# (docs/architecture/ui-test-evidence/README.md). Usage, from a clean checkout:
#   tools/architecture/ui-test-evidence.sh [log-dir] [--e2e]
set -u
cd "$(dirname "$0")/../.."
logs=${1:-$(mktemp -d)}; mkdir -p "$logs"
steps=(ci "run lint" "run typecheck" "run test" "run build")
[ "${2:-}" = "--e2e" ] && steps+=("run test:e2e")
echo "revision $(git rev-parse HEAD) $(git status --porcelain | grep -q . && echo dirty || echo clean)"
echo "node $(node -v) npm $(npm -v) lock $(sha256sum ui/package-lock.json | cut -c1-64)"
status=0
for s in "${steps[@]}"; do
  log="$logs/${s// /_}.log"; t0=$SECONDS
  npm --prefix ui $s >"$log" 2>&1; rc=$?; [ $rc -ne 0 ] && status=1
  printf '%s\texit=%s\t%ss\t%s\n' "npm --prefix ui $s" "$rc" "$((SECONDS - t0))" \
    "$(grep -hE 'Test Files|Tests  |passed \(|failed|flaky|skipped' "$log" | tr -s ' ' | paste -sd ';' -)"
done
echo "logs: $logs"
exit $status
