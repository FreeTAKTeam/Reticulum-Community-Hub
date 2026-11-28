# RCH UI test evidence for architecture changes

Reproducible frontend regression evidence for the generic UI architecture work
(UI Architecture 4/5, #385; companions #383, #384, #386). It reuses the existing
`ui/package-lock.json`, npm scripts and [test strategy](../../test-strategy.md).
No test stack was added. Source assessment: FreeTAKTeam/R3AKT
`docs/architecture/assessment-2026-11-28`. Report-only: nothing here gates CI.

## Toolchain

| Item | Value |
| --- | --- |
| Package manager | npm, single package in `ui/` |
| Lockfile | `ui/package-lock.json`, lockfileVersion 3; install with `npm --prefix ui ci` only |
| Node in CI | 20 (`.github/workflows/rust-pr-quality.yml`, UI matrix: lint, typecheck, test, build, test:e2e) |
| Node used for the evidence below | v24.18.0, npm 11.16.0 (Linux x64) |
| Lint | ESLint 8 (`eslint . --ext .ts,.vue`) |
| Typecheck | `vue-tsc --noEmit` (separate script; `vite build` does not typecheck) |
| Unit tests | Vitest 4.1.12, jsdom, `ui/tests/*.test.ts` and colocated `ui/src/**/*.spec.ts`; `e2e/**` excluded |
| Browser tests | Playwright 1.58.2, Chromium only |

## Locked procedure

From a clean checkout, at the repository root:

```bash
npm --prefix ui ci
npm --prefix ui run lint
npm --prefix ui run typecheck
npm --prefix ui run test
npm --prefix ui run build
npx --prefix ui playwright install chromium && npm --prefix ui run test:e2e   # browser tests
```

`tools/architecture/ui-test-evidence.sh [log-dir] [--e2e]` runs the same steps and
prints the revision (and whether the tree is clean), Node/npm versions, the lockfile
SHA-256, and one line per step with exit code, seconds and test counts. Logs go to
`log-dir`. It exits non-zero if any step fails.

## Baseline at `ad2e2e0` (main, 2026-11-28)

Revision `ad2e2e0a80e171a3fc195aea96b6b195803cd5da`, clean tree. Lockfile SHA-256
`9fcad084ac170426c136a2d50dd4abb57abf25d977e0425fa41d4ceda0c3f0c1`.

| Step | Exit | Wall time | Result |
| --- | --- | --- | --- |
| `npm --prefix ui ci` | 0 | 2 s | installed from lockfile |
| `npm --prefix ui run lint` | 0 | 4 s | 0 errors, 0 warnings |
| `npm --prefix ui run typecheck` | 0 | 5 s | 0 errors |
| `npm --prefix ui run test` | 0 | 5 s | 60 files, 285 tests passed; 0 failed, 0 skipped, 0 todo |
| `npm --prefix ui run build` | 0 | 6 s | built in 5.9 s |
| `npm --prefix ui run test:e2e` | 0 | 23 s | 3 + 1 passed; 0 failed, 0 flaky, 0 skipped |

The pilot's figure of 285 Vitest tests across 60 files at this revision is confirmed.

Stability: Vitest was run three times in total (285/285 each time). Playwright was
run with `--repeat-each=3` for both configs (9/9 and 3/3 passed). No flaky test was
seen.

### Skipped, focused and retried tests

- `grep -rnE '\.(skip|todo|only|fixme)\b'` over `ui/tests`, `ui/src` and `ui/e2e`:
  no matches. Nothing is skipped or marked todo, and no `.only` narrows a run.
- No retries: Vitest has no `retry` setting; Playwright sets `retries: 0` and
  `forbidOnly` in CI. A pass is a first-attempt pass.

### Known environmental items

- **jsdom canvas:** 8 `Not implemented: HTMLCanvasElement.prototype.getContext`
  messages print during `ui/tests/event-layer.test.ts` and other map tests. jsdom
  has no canvas; the tests still pass and assert nothing about canvas output.
  They are noise, not failures.
- **npm 11 install scripts:** npm 11 lists install scripts it did not run
  (`esbuild`, `vue-demi`) under `allow-scripts`. Lint, tests and build pass
  without them. CI uses Node 20 / npm 10, which runs them.
- **Build:** no warnings printed. The largest chunk, `vendor-maplibre`, is about
  1 MB (280 kB gzip).

## Browser tests

| Spec | Config | What it checks | Needs |
| --- | --- | --- | --- |
| `e2e/session.spec.ts` (3 tests) | `playwright.config.ts` | protected route redirects to login and keeps the destination on reload; missing remote credentials refused; remote credentials refused over insecure transport | production bundle via `npm run build && vite preview` on 127.0.0.1:4187 |
| `e2e/sensor-geometry.spec.ts` (1 test) | `playwright.sensor.config.ts` | native sensors render and unavailable coverage is removed, from `e2e/fixtures/r3s-native.json` | Vite dev server on 127.0.0.1:4188; RCH API calls to 127.0.0.1:18088 are intercepted by `page.route` |

Both need Chromium from `playwright install chromium` (`--with-deps` on a fresh
Linux host) and free ports 4187 and 4188. They need no RCH server, no credentials
and no network. They prove frontend behavior only, not server authorization,
delivery or interoperability. Failures keep traces and screenshots in
`ui/playwright-report/` and `ui/test-results/` (untracked); CI uploads them.

## Not run here

Operational integration checks are out of scope for UI architecture evidence and
were not run. No pass is claimed for them.

| Check | Reason not run |
| --- | --- |
| `scripts/release-readiness.ps1 -ServerOnlyAlpha` | server release gate; covers Rust, not generic UI changes |
| `-LiveTak` / `-LiveReticulum` gates | need external TAK/Reticulum infrastructure and environment variables |
| `scripts/local-reticulum-live-gate.ps1` | needs a sibling LXMF-rs `reticulumd` build |
| Rust `cargo fmt/clippy/test` | no Rust source is in scope for the UI architecture issues |

## Before/after template for refactoring PRs

PRs for #383, #384 and #386 copy this section into the PR description (or append
a row here) and fill it in. Run both columns from clean checkouts, for example
`git worktree add --detach /tmp/rch-before <base>`, with the same Node/npm.

```markdown
### UI test evidence

Node vX, npm Y. Lockfile SHA-256: <before> / <after> (state whether it changed and why).

| Step | Before `<base sha>` | After `<head sha>` |
| --- | --- | --- |
| npm --prefix ui ci | exit 0 | exit 0 |
| lint | exit 0, 0 warnings | exit 0, 0 warnings |
| typecheck | exit 0 | exit 0 |
| test | 60 files / 285 passed | N files / M passed |
| build | exit 0 | exit 0 |
| test:e2e | 4 passed / not run (reason) | 4 passed / not run (reason) |

Skipped, todo, flaky or retried tests: none / <list each, with file:line and reason>.
New or changed focused tests (synthetic fixtures, no live server): <file: what it checks>.
Confirmed the new tests can fail: <mutation tried and the failing tests>.
New failures attributable to this change: none / <list>.
```

Rules for filling it in:

- A step that was not run is written as "not run" with the reason, never as a pass.
- A test count that changes is explained: tests added, moved or deleted.
- Changed modules get focused component or pure-helper tests with synthetic
  fixtures, in `ui/tests/` or colocated `*.spec.ts`, using the existing Vitest setup.
- A flaky test is recorded with how it was seen (for example `--repeat-each`) and
  whether it also fails on unchanged `main`.

## Results by revision

| Commit | What | ci | lint | typecheck | test | build | e2e |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `ad2e2e0` | Baseline (`main`) | 0 | 0 | 0 | 0: 60 files / 285 passed | 0 | 0: 4 passed |
