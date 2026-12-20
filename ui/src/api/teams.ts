import { del as deleteRequest, post, put } from "./client";
import { endpoints } from "./endpoints";
import type { TeamMemberRecord, TeamRecord } from "../types/api";

export const saveTeamRecord = (payload: Record<string, unknown>): Promise<TeamRecord> =>
  post<TeamRecord>(endpoints.r3aktTeams, payload);

export const deleteTeamRecord = (teamUid: string): Promise<TeamRecord> =>
  deleteRequest<TeamRecord>(`${endpoints.r3aktTeams}/${encodeURIComponent(teamUid)}`);

export const saveTeamMemberRecord = (payload: Record<string, unknown>): Promise<TeamMemberRecord> =>
  post<TeamMemberRecord>(endpoints.r3aktTeamMembers, payload);

export const deleteTeamMemberRecord = (teamMemberUid: string): Promise<TeamMemberRecord> =>
  deleteRequest<TeamMemberRecord>(`${endpoints.r3aktTeamMembers}/${encodeURIComponent(teamMemberUid)}`);

export const replaceTeamMemberClients = (
  teamMemberUid: string,
  clientIdentities: string[]
): Promise<TeamMemberRecord> =>
  put<TeamMemberRecord>(`${endpoints.r3aktTeamMembers}/${encodeURIComponent(teamMemberUid)}/clients`, {
    client_identities: clientIdentities
  });

const isUnsupportedBatchEndpoint = (error: unknown): boolean => {
  const status = (error as { status?: number } | null)?.status;
  return status === 405;
};

export const reconcileTeamMemberClients = async (
  teamMemberUid: string,
  targetClientIdentities: string[],
  currentClients: string[]
): Promise<void> => {
  const normalize = (value: string) => value.trim().toLowerCase();
  const desired = new Set(targetClientIdentities.map(normalize).filter((item) => item.length > 0));
  const desiredList = [...desired];
  const current = new Set(currentClients.map(normalize).filter((item) => item.length > 0));

  const toAdd = desiredList.filter((item) => !current.has(item));
  const toRemove = [...current].filter((item) => !desired.has(item));
  if (toAdd.length === 0 && toRemove.length === 0) {
    return;
  }

  try {
    await replaceTeamMemberClients(teamMemberUid, desiredList);
    return;
  } catch (error) {
    if (!isUnsupportedBatchEndpoint(error)) {
      throw error;
    }
  }

  const linkPath = (clientIdentity: string) =>
    `${endpoints.r3aktTeamMembers}/${encodeURIComponent(teamMemberUid)}/clients/${encodeURIComponent(clientIdentity)}`;

  const settled = await Promise.allSettled([
    ...toAdd.map((clientIdentity) => put<TeamMemberRecord>(linkPath(clientIdentity))),
    ...toRemove.map((clientIdentity) => deleteRequest<TeamMemberRecord>(linkPath(clientIdentity)))
  ]);

  const failures = settled.filter((result): result is PromiseRejectedResult => result.status === "rejected");
  if (failures.length > 0) {
    throw failures[0].reason instanceof Error
      ? failures[0].reason
      : new Error(`Failed to update ${failures.length} team member client link(s)`);
  }
};
