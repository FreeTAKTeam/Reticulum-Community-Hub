import type { ComputedRef, Ref } from "vue";
import { assignMissionTaskWithAsset, deployMissionAsset, upsertMissionAssignment } from "../../api/missions";
import type { AssetRaw, AssignmentRaw, TeamMemberRaw } from "../../types/missions/raw";
import { resolveTeamMemberIdentity } from "../../utils/mission-formatting";
import { toStringList } from "../../utils/records";

export interface UseMissionTaskAssignmentsOptions {
  ensureMissionSelected: () => string;
  ensureChecklistTaskContext: () => Promise<{ checklistUid: string; taskUid: string }>;
  missionMembers: ComputedRef<Array<{ uid: string }>>;
  missionAssets: ComputedRef<Array<{ uid: string }>>;
  missionAssignmentsRaw: ComputedRef<AssignmentRaw[]>;
  memberRecords: Ref<TeamMemberRaw[]>;
  buildTimestampTag: () => string;
  upsertAssetRecord: (record: AssetRaw) => void;
  upsertAssignmentRecord: (record: AssignmentRaw) => void;
}

export const useMissionTaskAssignments = (options: UseMissionTaskAssignmentsOptions) => {
  const {
    ensureMissionSelected,
    ensureChecklistTaskContext,
    missionMembers,
    missionAssets,
    missionAssignmentsRaw,
    memberRecords,
    buildTimestampTag,
    upsertAssetRecord,
    upsertAssignmentRecord
  } = options;

  const ensureMemberIdentityForMission = async (): Promise<{ uid: string; identity: string }> => {
    const member = missionMembers.value[0];
    if (!member) {
      throw new Error("No mission member is assigned. Use Add Member to assign existing team members.");
    }
    const raw = memberRecords.value.find((entry) => String(entry.uid ?? "").trim() === member.uid);
    const identity = raw ? resolveTeamMemberIdentity(raw) : "";
    if (!identity) {
      throw new Error("Mission member identity is missing");
    }
    return { uid: member.uid, identity };
  };

  const deployAssetAction = async () => {
    const member = missionMembers.value[0];
    const payload: Record<string, unknown> = {
      name: `ASSET-${buildTimestampTag().slice(-6)}`,
      asset_type: "FIELD_UNIT",
      status: "AVAILABLE"
    };
    if (member?.uid) {
      payload.team_member_uid = member.uid;
    }
    const created = await deployMissionAsset(payload);
    upsertAssetRecord(created);
  };

  const assignTaskAction = async () => {
    const missionUid = ensureMissionSelected();
    const { taskUid } = await ensureChecklistTaskContext();
    const member = await ensureMemberIdentityForMission();
    const existingAssetUid = missionAssets.value[0]?.uid;
    const existing = missionAssignmentsRaw.value.find((entry) => String(entry.task_uid ?? "").trim() === taskUid);
    const { asset, assignment } = await assignMissionTaskWithAsset({
      assignment_uid: existing?.assignment_uid ? String(existing.assignment_uid) : undefined,
      mission_uid: missionUid,
      task_uid: taskUid,
      team_member_uid: member.uid,
      team_member_rns_identity: member.identity,
      asset_uid: existingAssetUid,
      default_asset_name: `ASSET-${buildTimestampTag().slice(-6)}`,
      status: "PENDING"
    });
    if (asset) {
      upsertAssetRecord(asset);
    }
    upsertAssignmentRecord(assignment);
  };

  const reassignTaskAction = async () => {
    if (missionMembers.value.length < 2) {
      throw new Error("At least two mission members are required. Use Add Member to assign another member.");
    }
    const assignment = missionAssignmentsRaw.value[0];
    if (!assignment) {
      await assignTaskAction();
      return;
    }
    const identities = missionMembers.value
      .map((member) => {
        const raw = memberRecords.value.find((entry) => String(entry.uid ?? "").trim() === member.uid);
        return raw ? resolveTeamMemberIdentity(raw) : "";
      })
      .filter((entry) => entry.length > 0);
    if (identities.length === 0) {
      throw new Error("No mission member identity available for reassignment");
    }
    const current = String(assignment.team_member_rns_identity ?? "").trim();
    const targetIdentity = identities.find((identity) => identity !== current) ?? identities[0];
    const payload: {
      assignment_uid?: string;
      mission_uid: string;
      task_uid: string;
      team_member_rns_identity: string;
      assets: string[];
      status: string;
    } = {
      mission_uid: String(assignment.mission_uid ?? ensureMissionSelected()),
      task_uid: String(assignment.task_uid ?? ""),
      team_member_rns_identity: targetIdentity,
      assets: toStringList(assignment.assets),
      status: String(assignment.status ?? "PENDING")
    };
    if (!payload.task_uid) {
      throw new Error("Assignment has no task UID");
    }
    if (assignment.assignment_uid) {
      payload.assignment_uid = String(assignment.assignment_uid);
    }
    const updated = await upsertMissionAssignment(payload);
    upsertAssignmentRecord(updated);
  };

  const revokeAssignmentAction = async () => {
    let assignment = missionAssignmentsRaw.value[0];
    if (!assignment) {
      await assignTaskAction();
      assignment = missionAssignmentsRaw.value[0];
    }
    if (!assignment) {
      throw new Error("No assignment is available to revoke");
    }
    const missionUid = String(assignment.mission_uid ?? ensureMissionSelected()).trim();
    const taskUid = String(assignment.task_uid ?? "").trim();
    const memberIdentity = String(assignment.team_member_rns_identity ?? "").trim();
    if (!missionUid || !taskUid || !memberIdentity) {
      throw new Error("Assignment payload is incomplete");
    }
    const updated = await upsertMissionAssignment({
      assignment_uid: String(assignment.assignment_uid ?? ""),
      mission_uid: missionUid,
      task_uid: taskUid,
      team_member_rns_identity: memberIdentity,
      assets: [],
      status: "REVOKED",
      notes: "Revoked from Mission workspace"
    });
    upsertAssignmentRecord(updated);
  };

  return {
    ensureMemberIdentityForMission,
    deployAssetAction,
    assignTaskAction,
    reassignTaskAction,
    revokeAssignmentAction
  };
};
