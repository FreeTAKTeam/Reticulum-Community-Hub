// Synthetic diagnostics for the report-only UI gate (#386). Ported from REM ui-gate.test.mjs.
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdirSync, mkdtempSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import test from "node:test";

import { ARCHGRAPH_VERSION, runGate } from "./ui-gate.mjs";

const archgraph = process.env.ARCHGRAPH || "archgraph";
const available = spawnSync(archgraph, ["--version"], { encoding: "utf8" }).stdout?.trim() === ARCHGRAPH_VERSION;
const skip = available ? false : `${ARCHGRAPH_VERSION} not on PATH or in $ARCHGRAPH`;
const today = "2026-11-28";

function tree(files) {
  const root = mkdtempSync(path.join(tmpdir(), "ui-gate-"));
  for (const [rel, text] of Object.entries(files)) {
    mkdirSync(path.dirname(path.join(root, rel)), { recursive: true });
    writeFileSync(path.join(root, rel), text);
  }
  return root;
}

// A small app that obeys the RCH policy: router -> pages -> stores -> api -> utils -> types.
const clean = {
  "ui/src/main.ts": "import \"./router/index\";\n",
  "ui/src/router/index.ts": "export const routes = [() => import(\"../pages/Home.vue\")];\n",
  "ui/src/types/domain.ts": "export type Status = \"Green\";\n",
  "ui/src/utils/format.ts": "import type { Status } from \"../types/domain\";\nexport const f = (s: Status) => s;\n",
  "ui/src/api/client.ts": "import { f } from \"../utils/format\";\nexport const get = f;\n",
  "ui/src/stores/app.ts": "import { get } from \"../api/client\";\nexport const s = get;\n",
  "ui/src/pages/Home.vue": "<script setup lang=\"ts\">\nimport { s } from \"../stores/app\";\n</script>\n",
};

test("a clean synthetic tree passes and matches its own baseline", { skip }, () => {
  const root = tree(clean);
  const first = runGate({ root, out: path.join(root, "out0"), archgraph, today, baseline: null });
  assert.equal(first.code, 0, first.summary);
  const again = runGate({ root, out: path.join(root, "out1"), archgraph, today, baseline: path.join(root, "out0/validation.json") });
  assert.equal(again.code, 0);
  assert.equal(again.report.counts.new, 0);
  assert.match(again.summary, /## New findings since baseline\n- none/);
});

test("a new cycle and a forbidden import are reported, without failing in report-only mode", { skip }, () => {
  const root = tree(clean);
  runGate({ root, out: path.join(root, "base"), archgraph, today, baseline: null });
  const baseline = path.join(root, "base/validation.json");
  // types -> utils breaks types-are-leaf; utils -> stores closes utils -> stores -> api -> utils.
  writeFileSync(path.join(root, "ui/src/types/domain.ts"),
    "import { f } from \"../utils/format\";\nexport type Status = \"Green\";\nexport const g = f;\n");
  writeFileSync(path.join(root, "ui/src/utils/format.ts"),
    "import { s } from \"../stores/app\";\nexport const f = (x: string) => x;\nexport const t = s;\n");

  const report = runGate({ root, out: path.join(root, "r"), archgraph, today, baseline });
  assert.equal(report.code, 0);
  const fresh = report.report.findings.filter((f) => f.baseline_state === "new").map((f) => f.rule);
  assert.ok(fresh.includes("cycle"), fresh.join());
  assert.ok(fresh.includes("types-are-leaf"), fresh.join());
  assert.match(report.summary, /\*\*types-are-leaf\*\*: `ui\/src\/types` → `ui\/src\/utils` \(`ui\/src\/types\/domain.ts:1`\)/);
  assert.match(report.summary, /New cycles:/);

  const blocking = runGate({ root, out: path.join(root, "b"), archgraph, today, baseline, blocking: true });
  assert.equal(blocking.code, 1);
});

test("a missing archgraph exits 2 instead of reporting clean", () => {
  const root = tree(clean);
  const result = runGate({ root, out: path.join(root, "x"), archgraph: path.join(root, "missing-archgraph"), today });
  assert.equal(result.code, 2);
  assert.match(result.summary, /broken/);
});

test("a missing source tree exits 2 instead of an empty clean graph", { skip }, () => {
  const root = tree({ "README.md": "no ui here\n" });
  const result = runGate({ root, out: path.join(root, "x"), archgraph, today, baseline: null });
  assert.equal(result.code, 2);
  assert.match(result.summary, /Source tree missing: ui\/src/);
});

test("a parser failure exits 2", { skip }, () => {
  const root = tree({ ...clean, "ui/src/pages/Broken.vue": "<script setup lang=\"ts\">\nimport x from \"y\";\n" });
  const result = runGate({ root, out: path.join(root, "x"), archgraph, today, baseline: null });
  assert.equal(result.code, 2, result.summary);
  assert.match(result.summary, /extraction failed/);
});

test("an invalid or unreadable policy exits 2", { skip }, () => {
  const root = tree({ ...clean, "bad.policy.json": "{\"schema\": \"nope\"}\n" });
  for (const policy of [path.join(root, "bad.policy.json"), path.join(root, "absent.policy.json")]) {
    const result = runGate({ root, out: path.join(root, "x"), archgraph, today, policy });
    assert.equal(result.code, 2, policy);
  }
});
