import type { ChecklistColumnRaw, DomainEventRaw, TeamMemberRaw } from "../types/missions/raw";
import { asRecord, toStringList } from "./records";
import { toSortedChecklistColumns } from "./checklist-presentation";

export const splitCommaSeparated = (value: string): string[] =>
  value
    .split(",")
    .map((item) => item.trim())
    .filter((item) => item.length > 0);

export const joinCommaSeparated = (value: string[] | undefined): string => (value && value.length ? value.join(", ") : "");

export const toOptionalInteger = (value: string): number | null => {
  const text = value.trim();
  if (!text) return null;
  const parsed = Number(text);
  if (!Number.isFinite(parsed)) return null;
  return Math.trunc(parsed);
};

export const toDatetimeLocalValue = (value?: string | null): string => {
  const text = String(value ?? "").trim();
  if (!text) return "";
  const parsed = new Date(text);
  if (Number.isNaN(parsed.getTime())) return "";
  const timezoneOffsetMs = parsed.getTimezoneOffset() * 60_000;
  return new Date(parsed.getTime() - timezoneOffsetMs).toISOString().slice(0, 16);
};

export const fromDatetimeLocalValue = (value: string): string | null => {
  const text = value.trim();
  if (!text) return null;
  const parsed = new Date(text);
  if (Number.isNaN(parsed.getTime())) return null;
  return parsed.toISOString();
};

export const formatCountdownSegment = (value: number): string => {
  const normalized = Number.isFinite(value) ? Math.max(0, Math.trunc(value)) : 0;
  return String(normalized).padStart(2, "0");
};

export const formatAuditTime = (value?: string | null): string => {
  if (!value) return "--:--:--";
  const parsed = new Date(value);
  if (Number.isNaN(parsed.getTime())) return value;
  return parsed.toLocaleTimeString([], { hour12: false });
};

export const toAuditTypeLabel = (value?: string | null): string => {
  const text = String(value ?? "").trim();
  if (!text) return "ACTIVITY";
  return text.replace(/[^A-Za-z0-9]+/g, "_").replace(/^_+|_+$/g, "").toUpperCase() || "ACTIVITY";
};

export const formatDomainEventMessage = (event: DomainEventRaw): string => {
  const payload = asRecord(event.payload ?? event.payload_summary);
  const name = payload.name;
  if (typeof name === "string" && name.trim()) return name.trim();
  const notes = payload.notes;
  if (typeof notes === "string" && notes.trim()) return notes.trim();
  const checklistUid = payload.checklist_uid;
  if (typeof checklistUid === "string" && checklistUid.trim()) return `Checklist ${checklistUid.trim()}`;
  const missionUid = payload.mission_uid ?? payload.mission_id;
  if (typeof missionUid === "string" && missionUid.trim()) return `Mission ${missionUid.trim()}`;
  return String(event.event_type ?? "domain.event").trim() || "domain.event";
};

export const resolveTeamMemberIdentity = (entry: TeamMemberRaw): string => {
  const rnsIdentity = String(entry.rns_identity ?? "").trim();
  if (rnsIdentity) return rnsIdentity;
  return toStringList(entry.client_identities)[0] ?? "";
};

export const toChecklistColumnPayload = (columns: ChecklistColumnRaw[]) =>
  toSortedChecklistColumns(columns).map((column, index) => ({
    column_name: String(column.column_name ?? `Column ${index + 1}`),
    display_order: index + 1,
    column_type: String(column.column_type ?? "SHORT_STRING"),
    column_editable: Boolean(column.column_editable ?? true),
    is_removable: Boolean(column.is_removable ?? true),
    system_key: column.system_key ?? undefined,
    background_color: column.background_color ?? undefined,
    text_color: column.text_color ?? undefined
  }));
