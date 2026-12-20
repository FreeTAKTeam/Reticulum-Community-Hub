import type {
  ChecklistCellRaw,
  ChecklistColumnRaw,
  ChecklistRaw,
  ChecklistTaskRaw,
  ChecklistTemplateOption,
  ChecklistTemplateSourceType,
  TemplateRaw
} from "../types/missions/raw";

export const CHECKLIST_TEMPLATE_SELECTION_SEPARATOR = "::";

export interface ChecklistTaskView {
  id: string;
  number: number;
  name: string;
  description: string;
  status: string;
  assignee: string;
  due_dtg: string;
  due_relative_minutes: number | null;
  completed_at: string;
  cells: number;
}

export interface ChecklistView {
  uid: string;
  mission_uid: string;
  name: string;
  description: string;
  created_at: string;
  mode: string;
  sync_state: string;
  origin_type: string;
  checklist_status: string;
  progress: number;
  pending_count: number;
  late_count: number;
  complete_count: number;
  tasks: ChecklistTaskView[];
}

export interface ChecklistDetailColumn {
  uid: string;
  name: string;
}

export interface ChecklistDetailRow {
  id: string;
  task_uid: string;
  number: number;
  done: boolean;
  column_values: Record<string, string>;
  due: string;
  status: string;
  completeDtg: string;
}

const toArray = <T>(value: unknown): T[] => (Array.isArray(value) ? (value as T[]) : []);

export const toEpoch = (value?: string | null): number => {
  if (!value) return 0;
  const parsed = Date.parse(value);
  return Number.isNaN(parsed) ? 0 : parsed;
};

export const normalizeTaskStatus = (value?: string | null): string => {
  const text = String(value ?? "PENDING").trim().toUpperCase();
  return text || "PENDING";
};

export const resolveTaskNameColumnUid = (checklist: ChecklistRaw): string | undefined => {
  const columns = toArray<ChecklistColumnRaw>(checklist.columns);
  const namedTask = columns.find((column) => String(column.column_name ?? "").trim().toUpperCase() === "TASK");
  if (namedTask?.column_uid) return namedTask.column_uid;
  const shortString = columns.find(
    (column) =>
      String(column.column_type ?? "").trim().toUpperCase() === "SHORT_STRING" &&
      String(column.system_key ?? "").trim().length === 0
  );
  if (shortString?.column_uid) return shortString.column_uid;
  return columns.find((column) => column.column_uid)?.column_uid;
};

export const resolveChecklistTaskName = (
  checklist: ChecklistRaw,
  task: ChecklistTaskRaw,
  preferredColumnUid?: string
): string => {
  const cells = toArray<ChecklistCellRaw>(task.cells);
  const taskColumnUid = preferredColumnUid ?? resolveTaskNameColumnUid(checklist);
  if (taskColumnUid) {
    const preferredCell = cells.find((cell) => String(cell.column_uid ?? "").trim() === taskColumnUid);
    if (typeof preferredCell?.value === "string" && preferredCell.value.trim()) {
      return preferredCell.value.trim();
    }
  }
  const firstTextCell = cells.find((cell) => typeof cell.value === "string" && cell.value.trim().length > 0);
  if (typeof firstTextCell?.value === "string") return firstTextCell.value.trim();
  const legacyValue = String(task.legacy_value ?? "").trim();
  if (legacyValue) return legacyValue;
  if (typeof task.number === "number") return `Task ${task.number}`;
  const taskUid = String(task.task_uid ?? "").trim();
  if (taskUid) return `Task ${taskUid.slice(0, 8)}`;
  return "Task";
};

export const resolveColumnUidByNames = (checklist: ChecklistRaw, candidateNames: string[]): string | undefined => {
  const normalizedCandidates = candidateNames
    .map((name) => name.trim().toUpperCase())
    .filter((name) => name.length > 0);
  if (!normalizedCandidates.length) return undefined;
  const columns = toArray<ChecklistColumnRaw>(checklist.columns);
  const exactMatch = columns.find((column) =>
    normalizedCandidates.includes(String(column.column_name ?? "").trim().toUpperCase())
  );
  return exactMatch?.column_uid;
};

export const resolveTaskDescription = (
  checklist: ChecklistRaw,
  task: ChecklistTaskRaw,
  preferredDescriptionColumnUid?: string,
  preferredTaskColumnUid?: string
): string => {
  const cells = toArray<ChecklistCellRaw>(task.cells);
  if (preferredDescriptionColumnUid) {
    const descriptionCell = cells.find((cell) => String(cell.column_uid ?? "").trim() === preferredDescriptionColumnUid);
    if (typeof descriptionCell?.value === "string" && descriptionCell.value.trim()) {
      return descriptionCell.value.trim();
    }
  }
  const fallback = cells.find((cell) => {
    const columnUid = String(cell.column_uid ?? "").trim();
    if (!columnUid || (preferredTaskColumnUid && columnUid === preferredTaskColumnUid)) return false;
    return typeof cell.value === "string" && cell.value.trim().length > 0;
  });
  if (typeof fallback?.value === "string") return fallback.value.trim();
  return "";
};

export const toSortedChecklistColumns = (columns: ChecklistColumnRaw[]): ChecklistColumnRaw[] =>
  [...columns].sort((left, right) => Number(left.display_order ?? 0) - Number(right.display_order ?? 0));

export const findDueColumnUid = (columns: ChecklistColumnRaw[]): string =>
  toSortedChecklistColumns(columns)
    .find((column) => String(column.system_key ?? "").trim().toUpperCase() === "DUE_RELATIVE_DTG")
    ?.column_uid?.trim() || "";

export const parseDueRelativeMinutes = (task: ChecklistTaskRaw, sourceDueColumnUid: string): number | undefined => {
  if (task.due_relative_minutes !== null && task.due_relative_minutes !== undefined) {
    const dueRelative = Number(task.due_relative_minutes);
    if (!Number.isNaN(dueRelative) && Number.isFinite(dueRelative)) return Math.trunc(dueRelative);
  }
  if (!sourceDueColumnUid) return undefined;
  const dueCell = toArray<ChecklistCellRaw>(task.cells).find(
    (cell) => String(cell.column_uid ?? "").trim() === sourceDueColumnUid
  );
  const parsed = Number(String(dueCell?.value ?? "").trim());
  if (Number.isNaN(parsed) || !Number.isFinite(parsed)) return undefined;
  return Math.trunc(parsed);
};

export const formatChecklistDateTime = (value?: string | null): string => {
  if (!value) return "--";
  const parsed = new Date(value);
  return Number.isNaN(parsed.getTime()) ? value : parsed.toLocaleString();
};

export const formatDueRelativeMinutesLabel = (value?: number | null): string => {
  const minutes = Number(value);
  if (!Number.isFinite(minutes)) return "-";
  const rounded = Math.trunc(minutes);
  const sign = rounded < 0 ? "-" : "+";
  const abs = Math.abs(rounded);
  const hours = String(Math.trunc(abs / 60)).padStart(2, "0");
  const mins = String(abs % 60).padStart(2, "0");
  return `T${sign}${hours}:${mins}`;
};

export const buildChecklistTemplateSelectionKey = (uid: string, sourceType: ChecklistTemplateSourceType): string => {
  const normalizedUid = String(uid ?? "").trim();
  return normalizedUid ? `${sourceType}${CHECKLIST_TEMPLATE_SELECTION_SEPARATOR}${normalizedUid}` : "";
};

export const parseChecklistTemplateSelectionKey = (
  value?: string | null
): { uid: string; sourceType: ChecklistTemplateSourceType | "" } => {
  const normalized = String(value ?? "").trim();
  if (!normalized) return { uid: "", sourceType: "" };
  const separatorIndex = normalized.indexOf(CHECKLIST_TEMPLATE_SELECTION_SEPARATOR);
  if (separatorIndex < 0) return { uid: normalized, sourceType: "" };
  const sourceType = normalized.slice(0, separatorIndex).trim() as ChecklistTemplateSourceType;
  const uid = normalized.slice(separatorIndex + CHECKLIST_TEMPLATE_SELECTION_SEPARATOR.length).trim();
  if ((sourceType === "template" || sourceType === "csv_import") && uid) return { uid, sourceType };
  return { uid, sourceType: "" };
};

export const hasPopulatedChecklistCells = (checklist: ChecklistRaw): boolean =>
  toArray<ChecklistTaskRaw>(checklist.tasks).some((task) =>
    toArray<ChecklistCellRaw>(task.cells).some((cell) => String(cell.value ?? "").trim().length > 0)
  );

export const isRenderableCsvImportTemplate = (checklist: ChecklistRaw): boolean => {
  const nonDueColumns = toArray<ChecklistColumnRaw>(checklist.columns).filter(
    (column) => String(column.system_key ?? "").trim().toUpperCase() !== "DUE_RELATIVE_DTG"
  );
  if (nonDueColumns.length > 1) return true;
  return hasPopulatedChecklistCells(checklist);
};

export const collectChecklistTemplateOptions = (
  templateRecords: TemplateRaw[],
  checklistRecords: ChecklistRaw[]
): ChecklistTemplateOption[] => {
  const serverTemplates: ChecklistTemplateOption[] = [];
  templateRecords.forEach((entry) => {
    const uid = String(entry.uid ?? "").trim();
    if (!uid) return;
    serverTemplates.push({
      uid,
      name: String(entry.template_name ?? uid),
      columns: toArray<ChecklistColumnRaw>(entry.columns).length,
      source_type: "template",
      task_rows: 0,
      description: String(entry.description ?? "").trim(),
      created_at: String(entry.created_at ?? ""),
      owner: String(entry.created_by_team_member_rns_identity ?? "").trim()
    });
  });

  const csvImportedTemplates: ChecklistTemplateOption[] = [];
  checklistRecords.forEach((entry) => {
    const uid = String(entry.uid ?? "").trim();
    if (!uid) return;
    const originType = String(entry.origin_type ?? "").trim().toUpperCase();
    if (originType !== "CSV_IMPORT") return;
    if (!isRenderableCsvImportTemplate(entry)) return;
    csvImportedTemplates.push({
      uid,
      name: String(entry.name ?? uid),
      columns: toArray<ChecklistColumnRaw>(entry.columns).length,
      source_type: "csv_import",
      task_rows: toArray<ChecklistTaskRaw>(entry.tasks).length,
      description: String(entry.description ?? "").trim(),
      created_at: String(entry.created_at ?? ""),
      owner: String(entry.created_by_team_member_rns_identity ?? "").trim()
    });
  });

  const seen = new Set<string>();
  return [...serverTemplates, ...csvImportedTemplates].filter((entry) => {
    if (seen.has(entry.uid)) return false;
    seen.add(entry.uid);
    return true;
  });
};

export const progressWidth = (value: number): string => {
  if (!Number.isFinite(value)) return "0%";
  return `${Math.max(0, Math.min(100, Math.round(value)))}%`;
};

export const statusChipClass = (status: string): string => {
  const normalized = normalizeTaskStatus(status);
  if (normalized.startsWith("COMPLETE")) return "checklist-chip-success";
  if (normalized === "LATE") return "checklist-chip-warning";
  return "checklist-chip-info";
};

export const syncChipClass = (syncState: string): string => {
  const normalized = String(syncState ?? "").trim().toUpperCase();
  if (normalized === "SYNCED") return "checklist-chip-success";
  if (normalized === "PENDING") return "checklist-chip-warning";
  return "checklist-chip-info";
};

export const modeChipClass = (mode: string): string => {
  const normalized = String(mode ?? "").trim().toUpperCase();
  if (normalized === "ONLINE") return "checklist-chip-info";
  if (normalized === "OFFLINE") return "checklist-chip-warning";
  return "checklist-chip-muted";
};

export const checklistOriginLabel = (originType?: string | null): string => {
  const normalized = String(originType ?? "").trim().toUpperCase();
  if (normalized === "CSV_IMPORT") return "CSV IMPORT";
  if (normalized === "RCH_TEMPLATE") return "TEMPLATE";
  if (normalized === "BLANK_TEMPLATE") return "BLANK";
  return normalized || "UNSPECIFIED";
};

export const checklistDescriptionLabel = (description: string): string =>
  String(description ?? "").trim() || "No description provided";

export const buildChecklistDraftName = (now = new Date()): string =>
  `Checklist ${now.toISOString().slice(11, 19).replace(/:/g, "")}`;

export const mapChecklistRawToView = (entry: ChecklistRaw): ChecklistView | null => {
  const checklistUid = String(entry.uid ?? "").trim();
  if (!checklistUid) return null;
  const preferredTaskColumnUid = resolveTaskNameColumnUid(entry);
  const preferredDescriptionColumnUid = resolveColumnUidByNames(entry, ["DESCRIPTION", "DETAILS", "NOTES"]);
  const tasks: ChecklistTaskView[] = toArray<ChecklistTaskRaw>(entry.tasks)
    .map((task) => {
      const taskUid = String(task.task_uid ?? "").trim();
      const taskStatus = normalizeTaskStatus(task.task_status ?? task.user_status);
      const taskName = resolveChecklistTaskName(entry, task, preferredTaskColumnUid);
      const taskDescription = resolveTaskDescription(
        entry,
        task,
        preferredDescriptionColumnUid,
        preferredTaskColumnUid
      );
      const assignee = String(task.completed_by_team_member_rns_identity ?? "").trim();
      return {
        id: taskUid || `${checklistUid}-task-${String(task.number ?? "0")}`,
        number: Number(task.number ?? 0),
        name: taskName,
        description: taskDescription,
        status: taskStatus,
        assignee: assignee || "-",
        due_dtg: String(task.due_dtg ?? ""),
        due_relative_minutes: Number.isFinite(Number(task.due_relative_minutes))
          ? Math.trunc(Number(task.due_relative_minutes))
          : null,
        completed_at: String(task.completed_at ?? ""),
        cells: toArray<ChecklistCellRaw>(task.cells).length
      };
    })
    .sort((left, right) => left.number - right.number);

  const missionUid = String(entry.mission_id ?? "").trim();
  const pendingCount = Number(entry.counts?.pending_count ?? NaN);
  const lateCount = Number(entry.counts?.late_count ?? NaN);
  const completeCount = Number(entry.counts?.complete_count ?? NaN);
  let computedPending = 0;
  let computedLate = 0;
  let computedComplete = 0;
  tasks.forEach((task) => {
    const status = normalizeTaskStatus(task.status);
    if (status.startsWith("COMPLETE")) computedComplete += 1;
    else if (status === "LATE") computedLate += 1;
    else computedPending += 1;
  });

  return {
    uid: checklistUid,
    mission_uid: missionUid,
    name: String(entry.name ?? checklistUid),
    description: String(entry.description ?? ""),
    created_at: String(entry.created_at ?? ""),
    mode: String(entry.mode ?? "UNKNOWN"),
    sync_state: String(entry.sync_state ?? "UNKNOWN"),
    origin_type: String(entry.origin_type ?? ""),
    checklist_status: normalizeTaskStatus(entry.checklist_status),
    progress: Number(entry.progress_percent ?? 0),
    pending_count: Number.isFinite(pendingCount) ? pendingCount : computedPending,
    late_count: Number.isFinite(lateCount) ? lateCount : computedLate,
    complete_count: Number.isFinite(completeCount) ? completeCount : computedComplete,
    tasks
  };
};

export const buildChecklistDetailColumns = (checklist: ChecklistRaw | null): ChecklistDetailColumn[] => {
  if (!checklist) return [];
  const dueColumnUid =
    toArray<ChecklistColumnRaw>(checklist.columns).find(
      (column) => String(column.system_key ?? "").trim().toUpperCase() === "DUE_RELATIVE_DTG"
    )?.column_uid ?? "";
  const columns = toArray<ChecklistColumnRaw>(checklist.columns)
    .map((column) => ({
      uid: String(column.column_uid ?? "").trim(),
      name: String(column.column_name ?? "").trim(),
      system_key: String(column.system_key ?? "").trim().toUpperCase(),
      display_order: Number(column.display_order ?? 0)
    }))
    .filter((column) => column.uid.length > 0 && column.system_key !== "DUE_RELATIVE_DTG")
    .sort((left, right) => left.display_order - right.display_order);

  const mergedColumns = [...columns];
  const knownColumnUids = new Set(mergedColumns.map((column) => column.uid));
  toArray<ChecklistTaskRaw>(checklist.tasks).forEach((task) => {
    toArray<ChecklistCellRaw>(task.cells).forEach((cell) => {
      const columnUid = String(cell.column_uid ?? "").trim();
      if (!columnUid || columnUid === String(dueColumnUid).trim() || knownColumnUids.has(columnUid)) return;
      knownColumnUids.add(columnUid);
      mergedColumns.push({ uid: columnUid, name: "", system_key: "", display_order: mergedColumns.length + 1000 });
    });
  });

  return mergedColumns.map((column, index) => ({
    uid: column.uid,
    name: column.name || `Column ${index + 1}`
  }));
};

export const buildChecklistDetailRows = (checklist: ChecklistRaw | null): ChecklistDetailRow[] => {
  if (!checklist) return [];
  const preferredTaskColumnUid = resolveTaskNameColumnUid(checklist);
  const dueColumnUid =
    toArray<ChecklistColumnRaw>(checklist.columns).find(
      (column) => String(column.system_key ?? "").trim().toUpperCase() === "DUE_RELATIVE_DTG"
    )?.column_uid ?? "";

  return toArray<ChecklistTaskRaw>(checklist.tasks)
    .map((task) => {
      const taskUid = String(task.task_uid ?? "").trim();
      const status = normalizeTaskStatus(task.task_status ?? task.user_status);
      const done = status.startsWith("COMPLETE");
      const dueDtg = String(task.due_dtg ?? "").trim();
      let due = dueDtg ? formatChecklistDateTime(dueDtg) : "-";
      if (!dueDtg && task.due_relative_minutes !== null && task.due_relative_minutes !== undefined) {
        due = formatDueRelativeMinutesLabel(task.due_relative_minutes);
      } else if (!dueDtg && dueColumnUid) {
        const dueCell = toArray<ChecklistCellRaw>(task.cells).find(
          (cell) => String(cell.column_uid ?? "").trim() === String(dueColumnUid).trim()
        );
        if (typeof dueCell?.value === "string" && dueCell.value.trim()) due = dueCell.value.trim();
      }

      const values = toArray<ChecklistCellRaw>(task.cells).reduce(
        (map, cell) => {
          const columnUid = String(cell.column_uid ?? "").trim();
          if (columnUid) map[columnUid] = String(cell.value ?? "").trim();
          return map;
        },
        {} as Record<string, string>
      );
      if (preferredTaskColumnUid && !values[preferredTaskColumnUid]) {
        values[preferredTaskColumnUid] = resolveChecklistTaskName(checklist, task, preferredTaskColumnUid);
      }

      return {
        id: taskUid || `task-${String(task.number ?? 0)}`,
        task_uid: taskUid,
        number: Number(task.number ?? 0),
        done,
        column_values: values,
        due,
        status,
        completeDtg: formatChecklistDateTime(task.completed_at)
      };
    })
    .sort((left, right) => left.number - right.number);
};
