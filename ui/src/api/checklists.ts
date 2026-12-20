import { del as deleteRequest, get, patch as patchRequest, post } from "./client";
import { endpoints } from "./endpoints";
import type {
  ChecklistCellRaw,
  ChecklistColumnRaw,
  ChecklistRaw,
  ChecklistTaskRaw
} from "../types/missions/raw";
import {
  findDueColumnUid,
  parseDueRelativeMinutes,
  resolveChecklistTaskName,
  toSortedChecklistColumns
} from "../utils/checklist-presentation";

export const CHECKLIST_MUTATION_TIMEOUT_MS = 90_000;

const toArray = <T>(value: unknown): T[] => (Array.isArray(value) ? (value as T[]) : []);

export const fetchChecklistByUid = (checklistUid: string): Promise<ChecklistRaw> =>
  get<ChecklistRaw>(`${endpoints.checklists}/${checklistUid}`);

export const deleteChecklistByUid = (checklistUid: string): Promise<unknown> =>
  deleteRequest(`${endpoints.checklists}/${checklistUid}`);

export const linkChecklistToMission = (checklistUid: string, missionUid: string | null): Promise<ChecklistRaw> =>
  patchRequest<ChecklistRaw>(`${endpoints.checklists}/${checklistUid}`, {
    patch: { mission_uid: missionUid }
  });

export const addChecklistTask = (
  checklistUid: string,
  payload: Record<string, unknown>,
  timeoutMs?: number
): Promise<ChecklistRaw> =>
  post<ChecklistRaw>(
    `${endpoints.checklists}/${checklistUid}/tasks`,
    payload,
    timeoutMs ? { timeoutMs } : undefined
  );

export const updateChecklistTaskStatus = (
  checklistUid: string,
  taskUid: string,
  userStatus: string,
  changedBy: string
): Promise<ChecklistRaw> =>
  post<ChecklistRaw>(`${endpoints.checklists}/${checklistUid}/tasks/${taskUid}/status`, {
    user_status: userStatus,
    changed_by_team_member_rns_identity: changedBy
  });

export const updateChecklistTaskCell = (
  checklistUid: string,
  taskUid: string,
  columnUid: string,
  value: string,
  updatedBy: string
): Promise<ChecklistRaw> =>
  patchRequest<ChecklistRaw>(`${endpoints.checklists}/${checklistUid}/tasks/${taskUid}/cells/${columnUid}`, {
    value,
    updated_by_team_member_rns_identity: updatedBy
  });

export const createChecklistFromTemplate = (params: {
  templateUid: string;
  missionUid?: string;
  name: string;
  sourceIdentity: string;
}): Promise<ChecklistRaw> =>
  post<ChecklistRaw>(
    endpoints.checklists,
    {
      template_uid: params.templateUid,
      mission_uid: params.missionUid,
      name: params.name,
      source_identity: params.sourceIdentity
    },
    { timeoutMs: CHECKLIST_MUTATION_TIMEOUT_MS }
  );

export const importChecklistCsv = (params: {
  csvFilename: string;
  csvBase64: string;
  sourceIdentity: string;
  missionUid?: string;
}): Promise<ChecklistRaw> =>
  post<ChecklistRaw>(endpoints.checklistsImportCsv, {
    csv_filename: params.csvFilename,
    csv_base64: params.csvBase64,
    source_identity: params.sourceIdentity,
    mission_uid: params.missionUid
  });

export const createChecklistRunFromCsvImport = async (params: {
  sourceChecklist: ChecklistRaw;
  checklistName: string;
  missionUid?: string;
  sourceIdentity: string;
  columnsPayload: unknown[];
  hydrateChecklist: (uid: string) => Promise<ChecklistRaw | null>;
}): Promise<ChecklistRaw> => {
  const { sourceChecklist, checklistName, missionUid, sourceIdentity, columnsPayload, hydrateChecklist } = params;
  const sourceColumns = toSortedChecklistColumns(toArray<ChecklistColumnRaw>(sourceChecklist.columns));
  if (!sourceColumns.length) {
    throw new Error("Selected CSV template has no columns");
  }

  const created = await post<ChecklistRaw>(
    endpoints.checklists,
    {
      mission_uid: missionUid,
      name: checklistName,
      origin_type: "RCH_TEMPLATE",
      source_identity: sourceIdentity,
      columns: columnsPayload
    },
    { timeoutMs: CHECKLIST_MUTATION_TIMEOUT_MS }
  );

  const createdChecklistUid = String(created.uid ?? "").trim();
  if (!createdChecklistUid) {
    throw new Error("Checklist creation failed");
  }

  const createdColumns = toSortedChecklistColumns(toArray<ChecklistColumnRaw>(created.columns));
  const sourceColumnUidByOrder = new Map<number, string>();
  sourceColumns.forEach((column, index) => {
    const columnUid = String(column.column_uid ?? "").trim();
    if (columnUid) sourceColumnUidByOrder.set(index + 1, columnUid);
  });

  const targetColumnUidByOrder = new Map<number, string>();
  createdColumns.forEach((column, index) => {
    const columnUid = String(column.column_uid ?? "").trim();
    if (columnUid) targetColumnUidByOrder.set(index + 1, columnUid);
  });

  const sourceToTargetColumnUid = new Map<string, string>();
  sourceColumnUidByOrder.forEach((sourceColumnUid, order) => {
    const targetColumnUid = targetColumnUidByOrder.get(order);
    if (targetColumnUid) sourceToTargetColumnUid.set(sourceColumnUid, targetColumnUid);
  });

  const sourceDueColumnUid = findDueColumnUid(sourceColumns);
  const sourceTasks = [...toArray<ChecklistTaskRaw>(sourceChecklist.tasks)].sort(
    (left, right) => Number(left.number ?? 0) - Number(right.number ?? 0)
  );

  for (let index = 0; index < sourceTasks.length; index += 1) {
    const sourceTask = sourceTasks[index];
    const taskNumber = index + 1;
    const dueRelativeMinutes = parseDueRelativeMinutes(sourceTask, sourceDueColumnUid);
    const taskPayload: Record<string, unknown> = { number: taskNumber };
    const legacyValue =
      String(sourceTask.legacy_value ?? "").trim() || resolveChecklistTaskName(sourceChecklist, sourceTask);
    if (legacyValue) taskPayload.legacy_value = legacyValue;
    if (dueRelativeMinutes !== undefined) taskPayload.due_relative_minutes = dueRelativeMinutes;

    const taskCreated = await addChecklistTask(createdChecklistUid, taskPayload, CHECKLIST_MUTATION_TIMEOUT_MS);
    const createdTaskUid = String(
      toArray<ChecklistTaskRaw>(taskCreated.tasks).find((task) => Number(task.number ?? 0) === taskNumber)?.task_uid ??
        ""
    ).trim();
    if (!createdTaskUid) continue;

    const sourceCells = toArray<ChecklistCellRaw>(sourceTask.cells);
    for (const sourceCell of sourceCells) {
      const sourceColumnUid = String(sourceCell.column_uid ?? "").trim();
      const targetColumnUid = sourceToTargetColumnUid.get(sourceColumnUid);
      const value = String(sourceCell.value ?? "").trim();
      if (!sourceColumnUid || !targetColumnUid || !value) continue;
      if (sourceColumnUid === sourceDueColumnUid) continue;
      await updateChecklistTaskCell(createdChecklistUid, createdTaskUid, targetColumnUid, value, sourceIdentity);
    }
  }

  const hydrated = await hydrateChecklist(createdChecklistUid);
  return hydrated ?? created;
};
