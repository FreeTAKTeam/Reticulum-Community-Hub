import { computed, ref } from "vue";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { useMissionZones } from "./useMissionZones";
import type { ZoneRaw } from "../../types/missions/raw";

const reconcileMock = vi.fn();
const createZoneMock = vi.fn();

vi.mock("../../api/missions", () => ({
  createZone: (...args: unknown[]) => createZoneMock(...args),
  reconcileMissionZones: (...args: unknown[]) => reconcileMock(...args)
}));

describe("useMissionZones", () => {
  beforeEach(() => {
    reconcileMock.mockReset();
    createZoneMock.mockReset();
  });

  const makeHarness = (missionUid = "m-1") => {
    const selectedMissionUid = ref(missionUid);
    const zoneRecords = ref<ZoneRaw[]>([]);
    const zoneDraftByMission = ref<Record<string, string[]>>({});
    const committedByMission = ref(new Map<string, string[]>([["m-1", ["z-1"]]]));
    const selectedZoneIds = computed(() => {
      const uid = selectedMissionUid.value;
      const draft = zoneDraftByMission.value[uid];
      return new Set(draft ?? committedByMission.value.get(uid) ?? []);
    });
    const pushToast = vi.fn();
    const upsertZoneRecord = vi.fn();
    const updateMissionZoneIds = vi.fn((uid: string, ids: string[]) => {
      committedByMission.value.set(uid, ids);
    });

    const zones = useMissionZones({
      selectedMissionUid,
      ensureMissionSelected: () => {
        if (!selectedMissionUid.value) throw new Error("Select a mission");
        return selectedMissionUid.value;
      },
      zoneRecords,
      zoneDraftByMission,
      selectedZoneIds,
      committedZoneIdsByMission: computed(() => committedByMission.value),
      upsertZoneRecord,
      updateMissionZoneIds,
      pushToast
    });

    return { zones, selectedMissionUid, zoneDraftByMission, pushToast, updateMissionZoneIds };
  };

  it("warns when toggling without a selected mission", () => {
    const { zones, pushToast, zoneDraftByMission } = makeHarness("");
    zones.toggleZone("z-2");
    expect(pushToast).toHaveBeenCalledWith("Select a mission before assigning zones", "warning");
    expect(zoneDraftByMission.value).toEqual({});
  });

  it("toggles zones in draft and clears draft on clean commit", async () => {
    reconcileMock.mockResolvedValueOnce({ appliedZoneIds: ["z-1", "z-2"], failures: [] });
    const { zones, zoneDraftByMission, updateMissionZoneIds } = makeHarness("m-1");

    zones.toggleZone("z-2");
    expect(zoneDraftByMission.value["m-1"]).toEqual(["z-1", "z-2"]);

    await zones.commitZonesAction();
    expect(updateMissionZoneIds).toHaveBeenCalledWith("m-1", ["z-1", "z-2"]);
    expect(zoneDraftByMission.value["m-1"]).toBeUndefined();
  });

  it("preserves draft and reconciles server state when commit partially fails", async () => {
    reconcileMock.mockResolvedValueOnce({
      appliedZoneIds: ["z-1"],
      failures: [{ zoneId: "z-2", operation: "link", error: new Error("500") }]
    });
    const { zones, zoneDraftByMission, updateMissionZoneIds } = makeHarness("m-1");

    zones.toggleZone("z-2");
    await expect(zones.commitZonesAction()).rejects.toThrow(/Failed to update 1 zone link/);
    expect(updateMissionZoneIds).toHaveBeenCalledWith("m-1", ["z-1"]);
    // Draft stays intact so operator does not lose their intent
    expect(zoneDraftByMission.value["m-1"]).toEqual(["z-1", "z-2"]);
  });
});
