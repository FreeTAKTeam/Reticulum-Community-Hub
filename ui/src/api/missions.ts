import { del as deleteRequest, get, patch as patchRequest, post, put } from "./client";
import { endpoints } from "./endpoints";
import type {
  AssetRaw,
  AssignmentRaw,
  ChecklistRaw,
  MissionChangeRaw,
  MissionRaw,
  TeamMemberRaw,
  TeamRaw,
  TemplateRaw,
  ZoneRaw
} from "../types/missions/raw";

export interface MissionSnapshotRaw {
  aggregate_uid?: string;
  aggregate_type?: string;
  state?: unknown;
  created_at?: string;
}

export interface ZoneReconcileResult {
  appliedZoneIds: string[];
  failures: Array<{ zoneId: string; operation: "link" | "unlink"; error: unknown }>;
}

export const createMission = (payload: Record<string, unknown>): Promise<MissionRaw> =>
  post<MissionRaw>(endpoints.r3aktMissions, payload);

export const updateMission = (missionUid: string, patch: Record<string, unknown>): Promise<MissionRaw> =>
  patchRequest<MissionRaw>(`${endpoints.r3aktMissions}/${encodeURIComponent(missionUid)}`, { patch });

export const broadcastMissionChange = (missionUid: string, sourceIdentity: string): Promise<MissionChangeRaw> =>
  post<MissionChangeRaw>(endpoints.r3aktMissionChanges, {
    mission_uid: missionUid,
    name: "Mission broadcast",
    change_type: "ADD_CONTENT",
    notes: "Broadcast emitted from mission workspace",
    team_member_rns_identity: sourceIdentity,
    timestamp: new Date().toISOString()
  });

export const linkTeamToMission = (teamUid: string, missionUid: string): Promise<TeamRaw> =>
  put<TeamRaw>(`${endpoints.r3aktTeams}/${encodeURIComponent(teamUid)}/missions/${encodeURIComponent(missionUid)}`);

export const unlinkTeamFromMission = (teamUid: string, missionUid: string): Promise<unknown> =>
  deleteRequest(`${endpoints.r3aktTeams}/${encodeURIComponent(teamUid)}/missions/${encodeURIComponent(missionUid)}`);

export const createMissionTeam = (payload: {
  mission_uid: string;
  mission_uids: string[];
  team_name: string;
  team_description: string;
}): Promise<TeamRaw> => post<TeamRaw>(endpoints.r3aktTeams, payload);

export const upsertMissionTeamMember = (payload: {
  uid: string;
  team_uid: string;
  rns_identity: string;
  display_name: string;
  role: string;
  callsign: string | null;
}): Promise<TeamMemberRaw> => post<TeamMemberRaw>(endpoints.r3aktTeamMembers, payload);

export const createZone = (payload: {
  name: string;
  points: Array<{ lat: number; lon: number }>;
}): Promise<ZoneRaw> => post<ZoneRaw>(endpoints.zones, payload);

export const replaceMissionZones = (missionUid: string, zoneIds: string[]): Promise<MissionRaw> =>
  put<MissionRaw>(`${endpoints.r3aktMissions}/${encodeURIComponent(missionUid)}/zones`, {
    zone_ids: zoneIds
  });

export const linkZoneToMission = (missionUid: string, zoneId: string): Promise<unknown> =>
  put(`${endpoints.r3aktMissions}/${encodeURIComponent(missionUid)}/zones/${encodeURIComponent(zoneId)}`);

export const unlinkZoneFromMission = (missionUid: string, zoneId: string): Promise<unknown> =>
  deleteRequest(`${endpoints.r3aktMissions}/${encodeURIComponent(missionUid)}/zones/${encodeURIComponent(zoneId)}`);

const isUnsupportedBatchEndpoint = (error: unknown): boolean => {
  const status = (error as { status?: number } | null)?.status;
  return status === 405;
};

/**
 * Reconciles mission zone links against the server.
 * Prefers the atomic Rust `PUT /api/r3akt/missions/{mission_uid}/zones` endpoint and falls back to
 * legacy per-item `Promise.allSettled` writes only when talking to a server that returns 404/405.
 */
export const reconcileMissionZones = async (
  missionUid: string,
  committedZoneIds: Iterable<string>,
  desiredZoneIds: Iterable<string>
): Promise<ZoneReconcileResult> => {
  const committed = new Set(committedZoneIds);
  const desired = new Set(desiredZoneIds);
  const desiredList = [...desired];
  const toLink = desiredList.filter((zoneId) => !committed.has(zoneId));
  const toUnlink = [...committed].filter((zoneId) => !desired.has(zoneId));

  if (toLink.length === 0 && toUnlink.length === 0) {
    return { appliedZoneIds: [...committed], failures: [] };
  }

  try {
    const updated = await replaceMissionZones(missionUid, desiredList);
    const appliedZoneIds = Array.isArray(updated?.zones)
      ? updated.zones.map((zoneId) => String(zoneId)).filter((zoneId) => zoneId.length > 0)
      : desiredList;
    return { appliedZoneIds, failures: [] };
  } catch (error) {
    if (!isUnsupportedBatchEndpoint(error)) {
      return {
        appliedZoneIds: [...committed],
        failures: [{ zoneId: missionUid, operation: "link", error }]
      };
    }
  }

  const ops: Array<{ zoneId: string; operation: "link" | "unlink"; promise: Promise<unknown> }> = [
    ...toLink.map((zoneId) => ({ zoneId, operation: "link" as const, promise: linkZoneToMission(missionUid, zoneId) })),
    ...toUnlink.map((zoneId) => ({
      zoneId,
      operation: "unlink" as const,
      promise: unlinkZoneFromMission(missionUid, zoneId)
    }))
  ];

  const settled = await Promise.allSettled(ops.map((op) => op.promise));
  const applied = new Set(committed);
  const failures: ZoneReconcileResult["failures"] = [];

  settled.forEach((result, index) => {
    const op = ops[index];
    if (result.status === "fulfilled") {
      if (op.operation === "link") applied.add(op.zoneId);
      else applied.delete(op.zoneId);
    } else {
      failures.push({ zoneId: op.zoneId, operation: op.operation, error: result.reason });
    }
  });

  return { appliedZoneIds: [...applied], failures };
};

export const deployMissionAsset = (payload: Record<string, unknown>): Promise<AssetRaw> =>
  post<AssetRaw>(endpoints.r3aktAssets, payload);

export const upsertMissionAssignment = (payload: {
  assignment_uid?: string;
  mission_uid: string;
  task_uid: string;
  team_member_rns_identity: string;
  assets: string[];
  status: string;
  notes?: string;
}): Promise<AssignmentRaw> => post<AssignmentRaw>(endpoints.r3aktAssignments, payload);

export interface AssignMissionTaskWithAssetResult {
  asset: AssetRaw | null;
  assignment: AssignmentRaw;
}

/**
 * Atomically provisions a default FIELD_UNIT asset (when `asset_uid` is omitted) and upserts the
 * mission task assignment in one Rust transaction. Falls back to the legacy 2-step flow only on
 * HTTP 404/405 (Python RCH 2.9.x compatibility).
 */
export const assignMissionTaskWithAsset = async (payload: {
  assignment_uid?: string;
  mission_uid: string;
  task_uid: string;
  team_member_uid?: string;
  team_member_rns_identity: string;
  asset_uid?: string;
  default_asset_name?: string;
  status?: string;
  notes?: string;
}): Promise<AssignMissionTaskWithAssetResult> => {
  try {
    const response = await post<{ asset?: AssetRaw | null; assignment: AssignmentRaw }>(
      `${endpoints.r3aktAssignments}/assign`,
      payload
    );
    return {
      asset: response.asset ?? null,
      assignment: response.assignment
    };
  } catch (error) {
    const status = (error as { status?: number } | null)?.status;
    if (status !== 404 && status !== 405) {
      throw error;
    }
  }

  let createdAsset: AssetRaw | null = null;
  let resolvedAssetUid = payload.asset_uid?.trim() ?? "";
  if (!resolvedAssetUid) {
    const assetPayload: Record<string, unknown> = {
      name: payload.default_asset_name ?? "ASSET-FIELD",
      asset_type: "FIELD_UNIT",
      status: "AVAILABLE"
    };
    if (payload.team_member_uid) {
      assetPayload.team_member_uid = payload.team_member_uid;
    }
    createdAsset = await deployMissionAsset(assetPayload);
    resolvedAssetUid = String(createdAsset.asset_uid ?? "").trim();
    if (!resolvedAssetUid) {
      throw new Error("No mission asset is available");
    }
  }

  const assignment = await upsertMissionAssignment({
    assignment_uid: payload.assignment_uid,
    mission_uid: payload.mission_uid,
    task_uid: payload.task_uid,
    team_member_rns_identity: payload.team_member_rns_identity,
    assets: [resolvedAssetUid],
    status: payload.status ?? "PENDING",
    notes: payload.notes
  });
  return { asset: createdAsset, assignment };
};

export const joinChecklist = (checklistUid: string, sourceIdentity: string): Promise<ChecklistRaw> =>
  post<ChecklistRaw>(`${endpoints.checklists}/${checklistUid}/join`, { source_identity: sourceIdentity });

export const uploadChecklist = (checklistUid: string, sourceIdentity: string): Promise<ChecklistRaw> =>
  post<ChecklistRaw>(`${endpoints.checklists}/${checklistUid}/upload`, { source_identity: sourceIdentity });

export const publishChecklistToFeed = (
  checklistUid: string,
  missionFeedUid: string,
  sourceIdentity: string
): Promise<unknown> =>
  post(`${endpoints.checklists}/${checklistUid}/feeds/${encodeURIComponent(missionFeedUid)}`, {
    source_identity: sourceIdentity
  });

export const fetchChecklistTemplates = (): Promise<{ templates?: TemplateRaw[] }> =>
  get<{ templates?: TemplateRaw[] }>(endpoints.checklistTemplates);

export const fetchMissionSnapshots = (): Promise<MissionSnapshotRaw[]> =>
  get<MissionSnapshotRaw[]>(endpoints.r3aktSnapshots);
