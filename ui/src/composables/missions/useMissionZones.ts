import type { ComputedRef, Ref } from "vue";
import { createZone, reconcileMissionZones } from "../../api/missions";
import type { ZoneRaw } from "../../types/missions/raw";

export interface UseMissionZonesOptions {
  selectedMissionUid: Ref<string>;
  ensureMissionSelected: () => string;
  zoneRecords: Ref<ZoneRaw[]>;
  zoneDraftByMission: Ref<Record<string, string[]>>;
  selectedZoneIds: ComputedRef<Iterable<string>>;
  committedZoneIdsByMission: ComputedRef<Map<string, string[]>>;
  upsertZoneRecord: (record: ZoneRaw) => void;
  updateMissionZoneIds: (missionUid: string, zoneIds: string[]) => void;
  pushToast: (message: string, tone: "success" | "warning" | "error" | "info" | "danger") => void;
}

export const useMissionZones = (options: UseMissionZonesOptions) => {
  const {
    selectedMissionUid,
    ensureMissionSelected,
    zoneRecords,
    zoneDraftByMission,
    selectedZoneIds,
    committedZoneIdsByMission,
    upsertZoneRecord,
    updateMissionZoneIds,
    pushToast
  } = options;

  const toggleZone = (zoneUid: string) => {
    const missionUid = selectedMissionUid.value;
    if (!missionUid) {
      pushToast("Select a mission before assigning zones", "warning");
      return;
    }
    const next = new Set(selectedZoneIds.value);
    if (next.has(zoneUid)) next.delete(zoneUid);
    else next.add(zoneUid);
    zoneDraftByMission.value = {
      ...zoneDraftByMission.value,
      [missionUid]: [...next]
    };
  };

  const createZoneAction = async () => {
    const baseOffset = zoneRecords.value.length * 0.02;
    const lat = 34.0 + baseOffset;
    const lon = -118.0 + baseOffset;
    const name = `Mission Zone ${zoneRecords.value.length + 1}`;
    const points = [
      { lat, lon },
      { lat: lat + 0.01, lon },
      { lat: lat + 0.01, lon: lon + 0.01 },
      { lat, lon: lon + 0.01 }
    ];
    const created = await createZone({ name, points });

    const missionUid = selectedMissionUid.value;
    const zoneUid = String(created.zone_id ?? "").trim();
    if (zoneUid) {
      upsertZoneRecord({
        ...created,
        zone_id: zoneUid,
        name: String(created.name ?? name),
        points: created.points ?? points
      });
    }
    if (missionUid && zoneUid) {
      const next = new Set(selectedZoneIds.value);
      next.add(zoneUid);
      zoneDraftByMission.value = {
        ...zoneDraftByMission.value,
        [missionUid]: [...next]
      };
    }
  };

  const commitZonesAction = async () => {
    const missionUid = ensureMissionSelected();
    const committed = committedZoneIdsByMission.value.get(missionUid) ?? [];
    const { appliedZoneIds, failures } = await reconcileMissionZones(missionUid, committed, selectedZoneIds.value);

    updateMissionZoneIds(missionUid, appliedZoneIds);

    if (failures.length > 0) {
      throw new Error(
        `Failed to update ${failures.length} zone link(s); applied state reconciled to server`
      );
    }

    const nextDraft = { ...zoneDraftByMission.value };
    delete nextDraft[missionUid];
    zoneDraftByMission.value = nextDraft;
  };

  return {
    toggleZone,
    createZoneAction,
    commitZonesAction
  };
};
