import { post, put, request } from "./client";
import { endpoints } from "./endpoints";
import type { MissionAccessAssignmentRecord, OperationRightGrantRecord } from "../types/api";

export interface MissionAccessBatchChange {
  action: "assign" | "revoke";
  mission_uid: string;
  subject_type: string;
  subject_id: string;
  role?: string;
  assigned_by?: string;
}

export interface OperationGrantBatchChange {
  action: "grant" | "revoke";
  subject_type: string;
  subject_id: string;
  operation: string;
  scope_type: string;
  scope_id?: string | null;
  granted_by?: string;
}

export interface RightsBatchApplyRequest {
  mission_access_changes: MissionAccessBatchChange[];
  grant_changes: OperationGrantBatchChange[];
}

export interface RightsBatchApplyResponse {
  applied_mission_access?: unknown[];
  applied_grants?: unknown[];
}

const isUnsupportedBatchEndpoint = (error: unknown): boolean => {
  const status = (error as { status?: number } | null)?.status;
  return status === 404 || status === 405;
};

/**
 * Applies mission-access and operation-right changes atomically on Rust `r3akt-rch-server`.
 * Falls back to legacy sequential `PUT`/`DELETE` calls only when talking to a server without
 * `POST /api/r3akt/rights/batch` (HTTP 404/405, e.g. Python RCH 2.9.x).
 */
export const applyRightsBatch = async (payload: RightsBatchApplyRequest): Promise<void> => {
  if (payload.mission_access_changes.length === 0 && payload.grant_changes.length === 0) {
    return;
  }

  try {
    await post<RightsBatchApplyResponse>(`${endpoints.r3aktRightsGrants.replace(/\/grants$/, "")}/batch`, payload);
    return;
  } catch (error) {
    if (!isUnsupportedBatchEndpoint(error)) {
      throw error;
    }
  }

  for (const change of payload.mission_access_changes) {
    if (change.action === "assign") {
      await put<MissionAccessAssignmentRecord>(endpoints.r3aktMissionAccess, {
        mission_uid: change.mission_uid,
        subject_type: change.subject_type,
        subject_id: change.subject_id,
        role: change.role,
        assigned_by: change.assigned_by ?? "ui"
      });
    } else {
      await request<void>(endpoints.r3aktMissionAccess, {
        method: "DELETE",
        body: {
          mission_uid: change.mission_uid,
          subject_type: change.subject_type,
          subject_id: change.subject_id
        }
      });
    }
  }

  for (const change of payload.grant_changes) {
    const body = {
      subject_type: change.subject_type,
      subject_id: change.subject_id,
      operation: change.operation,
      scope_type: change.scope_type,
      scope_id: change.scope_id ?? null,
      granted_by: change.granted_by ?? "ui"
    };
    if (change.action === "grant") {
      await put<OperationRightGrantRecord>(endpoints.r3aktRightsGrants, body);
    } else {
      await request<void>(endpoints.r3aktRightsGrants, {
        method: "DELETE",
        body
      });
    }
  }
};
