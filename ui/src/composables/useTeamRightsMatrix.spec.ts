import { afterEach, expect, it, vi } from "vitest";
import { createPinia } from "pinia";
import { createApp, ref } from "vue";
import { get } from "../api/client";
import { applyRightsBatch } from "../api/rights";
import { useTeamRightsMatrix } from "./useTeamRightsMatrix";

vi.mock("../api/client", () => ({ get: vi.fn() }));
vi.mock("../api/rights", () => ({ applyRightsBatch: vi.fn() }));

const VIDEO = "mission.video.publish";
let unmount = () => {};
afterEach(() => unmount());

it("shows video as held by default, and saves only a revoke", async () => {
  vi.mocked(get).mockImplementation(async (path) =>
    path.includes("definitions") ? { operations: [VIDEO, "topic.read"], mission_role_bundles: {} } : []);
  let matrix!: ReturnType<typeof useTeamRightsMatrix>;
  const app = createApp({
    setup() {
      matrix = useTeamRightsMatrix({
        teams: ref([{ uid: "team" }]), teamMembers: ref([{ uid: "ana", team_uid: "team" }]), missions: ref([])
      });
      return () => null;
    }
  }).use(createPinia());
  app.mount(document.createElement("div"));
  unmount = () => app.unmount();
  matrix.scopeMode.value = "global";
  await vi.waitFor(() => expect(matrix.visibleOperations.value).toHaveLength(2));
  await vi.waitFor(() => expect(matrix.loading.value).toBe(false));
  expect(matrix.cellEnabled("ana", VIDEO)).toBe(true);
  expect(matrix.cellEnabled("ana", "topic.read")).toBe(false);

  await matrix.applyChanges();
  expect(vi.mocked(applyRightsBatch).mock.lastCall?.[0].grant_changes).toEqual([]);
  matrix.toggleOperation("ana", VIDEO);
  await matrix.applyChanges();
  expect(vi.mocked(applyRightsBatch).mock.lastCall?.[0].grant_changes)
    .toMatchObject([{ action: "revoke", subject_id: "ana", operation: VIDEO, scope_type: "global" }]);
});
