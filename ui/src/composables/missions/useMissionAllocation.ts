import type { ComputedRef, Ref } from "vue";
import type { Router } from "vue-router";
import { createMissionTeam, linkTeamToMission, upsertMissionTeamMember } from "../../api/missions";
import type { TeamMemberRaw, TeamRaw } from "../../types/missions/raw";
import type { SelectOption } from "../../types/ui";
import { resolveTeamMemberIdentity } from "../../utils/mission-formatting";

export interface UseMissionAllocationOptions {
  router: Router;
  ensureMissionSelected: () => string;
  selectedMissionName: ComputedRef<string>;
  missionTeams: ComputedRef<Array<{ uid: string }>>;
  missionTeamUidSet: ComputedRef<Set<string>>;
  teamAllocationExistingTeamOptions: ComputedRef<SelectOption[]>;
  memberRecords: Ref<TeamMemberRaw[]>;
  teamAllocationModalOpen: Ref<boolean>;
  teamAllocationSubmitting: Ref<boolean>;
  teamAllocationExistingTeamUid: Ref<string>;
  teamAllocationNewTeamName: Ref<string>;
  teamAllocationNewTeamDescription: Ref<string>;
  memberAllocationModalOpen: Ref<boolean>;
  memberAllocationSubmitting: Ref<boolean>;
  memberAllocationTeamUid: Ref<string>;
  memberAllocationMemberUid: Ref<string>;
  upsertTeamRecord: (record: TeamRaw) => void;
  updateTeamMissionLink: (teamUid: string, missionUid: string, linked: boolean) => void;
  upsertMemberRecord: (record: TeamMemberRaw) => void;
  pushToast: (message: string, tone: "success" | "warning" | "error" | "info" | "danger") => void;
  handleApiError: (error: unknown, fallback: string) => void;
}

export const useMissionAllocation = (options: UseMissionAllocationOptions) => {
  const {
    router,
    ensureMissionSelected,
    selectedMissionName,
    missionTeams,
    missionTeamUidSet,
    teamAllocationExistingTeamOptions,
    memberRecords,
    teamAllocationModalOpen,
    teamAllocationSubmitting,
    teamAllocationExistingTeamUid,
    teamAllocationNewTeamName,
    teamAllocationNewTeamDescription,
    memberAllocationModalOpen,
    memberAllocationSubmitting,
    memberAllocationTeamUid,
    memberAllocationMemberUid,
    upsertTeamRecord,
    updateTeamMissionLink,
    upsertMemberRecord,
    pushToast,
    handleApiError
  } = options;

  const resetTeamAllocationModalDraft = () => {
    teamAllocationExistingTeamUid.value = teamAllocationExistingTeamOptions.value[1]?.value ?? "";
    const missionName = selectedMissionName.value || "Mission";
    teamAllocationNewTeamName.value = `${missionName} Team ${missionTeams.value.length + 1}`;
    teamAllocationNewTeamDescription.value = "";
  };

  const openTeamAllocationModal = () => {
    ensureMissionSelected();
    resetTeamAllocationModalDraft();
    teamAllocationModalOpen.value = true;
  };

  const closeTeamAllocationModal = () => {
    if (teamAllocationSubmitting.value) return;
    teamAllocationModalOpen.value = false;
  };

  const assignExistingTeamToMission = async () => {
    const missionUid = ensureMissionSelected();
    const teamUid = teamAllocationExistingTeamUid.value.trim();
    if (!teamUid) throw new Error("Select a team to assign");
    if (missionTeamUidSet.value.has(teamUid)) throw new Error("Selected team is already linked to this mission");
    teamAllocationSubmitting.value = true;
    try {
      const updated = await linkTeamToMission(teamUid, missionUid);
      if (updated?.uid) upsertTeamRecord(updated);
      else updateTeamMissionLink(teamUid, missionUid, true);
      teamAllocationModalOpen.value = false;
      pushToast("Team linked to mission", "success");
    } catch (error) {
      handleApiError(error, "Unable to link team to mission");
    } finally {
      teamAllocationSubmitting.value = false;
    }
  };

  const createMissionTeamFromModal = async () => {
    const missionUid = ensureMissionSelected();
    const teamName = teamAllocationNewTeamName.value.trim();
    if (!teamName) throw new Error("Team name is required");
    teamAllocationSubmitting.value = true;
    try {
      const created = await createMissionTeam({
        mission_uid: missionUid,
        mission_uids: [missionUid],
        team_name: teamName,
        team_description: teamAllocationNewTeamDescription.value.trim() || "Created from Mission workspace"
      });
      upsertTeamRecord(created);
      teamAllocationModalOpen.value = false;
      pushToast("Mission team created", "success");
    } catch (error) {
      handleApiError(error, "Unable to create mission team");
    } finally {
      teamAllocationSubmitting.value = false;
    }
  };

  const resetMemberAllocationModalDraft = () => {
    memberAllocationTeamUid.value = missionTeams.value[0]?.uid ?? "";
    memberAllocationMemberUid.value = "";
  };

  const openMemberAllocationModal = () => {
    ensureMissionSelected();
    if (!missionTeams.value.length) {
      throw new Error("Assign a team to this mission before adding members");
    }
    resetMemberAllocationModalDraft();
    memberAllocationModalOpen.value = true;
  };

  const closeMemberAllocationModal = () => {
    if (memberAllocationSubmitting.value) return;
    memberAllocationModalOpen.value = false;
  };

  const assignExistingMemberToTeam = async () => {
    const selectedMemberUid = memberAllocationMemberUid.value.trim();
    const teamUid = memberAllocationTeamUid.value.trim();
    if (!selectedMemberUid || !teamUid) throw new Error("Select both a team and a member");

    const selectedMember = memberRecords.value.find((entry) => String(entry.uid ?? "").trim() === selectedMemberUid);
    if (!selectedMember) throw new Error("Selected member could not be resolved");
    const identity = resolveTeamMemberIdentity(selectedMember);
    if (!identity) throw new Error("Selected member has no RNS identity");
    if (String(selectedMember.team_uid ?? "").trim() === teamUid) {
      throw new Error("Selected member is already assigned to this team");
    }

    memberAllocationSubmitting.value = true;
    try {
      const updated = await upsertMissionTeamMember({
        uid: selectedMemberUid,
        team_uid: teamUid,
        rns_identity: identity,
        display_name: String(selectedMember.display_name ?? selectedMember.callsign ?? identity).trim() || identity,
        role: selectedMember.role ?? "TEAM_MEMBER",
        callsign: selectedMember.callsign ?? null
      });
      upsertMemberRecord(updated);
      memberAllocationModalOpen.value = false;
      pushToast("Team member assigned", "success");
    } catch (error) {
      handleApiError(error, "Unable to assign team member");
    } finally {
      memberAllocationSubmitting.value = false;
    }
  };

  const openTeamMemberCreateWorkspace = async () => {
    const preferredTeamUid = memberAllocationTeamUid.value.trim() || missionTeams.value[0]?.uid || "";
    await router.push({
      path: "/users",
      query: {
        tab: "team-members",
        create_team_member: "1",
        team_uid: preferredTeamUid || undefined
      }
    });
  };

  return {
    openTeamAllocationModal,
    closeTeamAllocationModal,
    assignExistingTeamToMission,
    createMissionTeamFromModal,
    openMemberAllocationModal,
    closeMemberAllocationModal,
    assignExistingMemberToTeam,
    openTeamMemberCreateWorkspace
  };
};
