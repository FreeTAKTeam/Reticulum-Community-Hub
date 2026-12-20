import {
  getEntryValue,
  parseBool,
  parseConfigList,
  removeEntry,
  serializeConfigList,
  setEntryValue,
  type KeyValueItem,
  type ReticulumInterfaceConfig
} from "./reticulum-config";
import type { ReticulumFieldDefinition } from "./reticulum-interface-schema";

export type SubinterfaceRow = {
  vport: string;
  frequency: string;
  bandwidth: string;
  txpower: string;
  spreadingfactor: string;
  codingrate: string;
  flow_control: boolean;
  airtime_limit_short: string;
  airtime_limit_long: string;
  outgoing: boolean;
  enabled: boolean;
};

export const createEmptySubinterfaceRow = (): SubinterfaceRow => ({
  vport: "",
  frequency: "",
  bandwidth: "",
  txpower: "",
  spreadingfactor: "",
  codingrate: "",
  flow_control: false,
  airtime_limit_short: "",
  airtime_limit_long: "",
  outgoing: false,
  enabled: true
});

export const filterExtras = (entries: KeyValueItem[], reserved: string[]): KeyValueItem[] =>
  entries.filter((entry) => !reserved.includes(entry.key.trim().toLowerCase()));

export const mergeExtras = (entries: KeyValueItem[], reserved: string[], next: KeyValueItem[]): void => {
  const reservedEntries = entries.filter((entry) => reserved.includes(entry.key.trim().toLowerCase()));
  const sanitized = next.filter((entry) => entry.key.trim().length > 0);
  entries.splice(0, entries.length, ...reservedEntries, ...sanitized);
};

export const resolveInterfaceFieldValue = (
  iface: ReticulumInterfaceConfig,
  field: ReticulumFieldDefinition
): string | undefined => {
  const keys = [field.key, ...(field.aliases ?? [])];
  for (const key of keys) {
    const value = getEntryValue(iface.settings, key);
    if (value !== undefined) return value;
  }
  return undefined;
};

export const setInterfaceFieldValue = (
  iface: ReticulumInterfaceConfig,
  field: ReticulumFieldDefinition,
  nextValue: string | boolean
): void => {
  const keys = [field.key, ...(field.aliases ?? [])];
  keys.forEach((key) => removeEntry(iface.settings, key));

  if (field.kind === "boolean") {
    const boolValue = typeof nextValue === "boolean" ? nextValue : parseBool(String(nextValue), false);
    setEntryValue(iface.settings, field.key, boolValue ? "yes" : "no");
    return;
  }

  if (field.kind === "list") {
    const serialized = serializeConfigList(parseConfigList(String(nextValue)));
    if (!serialized) return;
    setEntryValue(iface.settings, field.key, serialized);
    return;
  }

  const value = String(nextValue).trim();
  if (!value) return;
  setEntryValue(iface.settings, field.key, value);
};

export const formatFieldTextValue = (value: string | undefined, field: ReticulumFieldDefinition): string => {
  if (value === undefined) return "";
  if (field.kind === "list") return parseConfigList(value).join(", ");
  return value;
};

export const setSectionFieldValue = (
  section: KeyValueItem[],
  field: ReticulumFieldDefinition,
  nextValue: string | boolean
): void => {
  if (field.kind === "boolean") {
    const boolValue = typeof nextValue === "boolean" ? nextValue : parseBool(String(nextValue), false);
    setEntryValue(section, field.key, boolValue ? "yes" : "no");
    return;
  }
  if (field.kind === "list") {
    const serialized = serializeConfigList(parseConfigList(String(nextValue)));
    if (!serialized) {
      removeEntry(section, field.key);
      return;
    }
    setEntryValue(section, field.key, serialized);
    return;
  }
  const value = String(nextValue).trim();
  if (!value) {
    removeEntry(section, field.key);
    return;
  }
  setEntryValue(section, field.key, value);
};

export const parseSubinterfaceRows = (value: string | undefined): SubinterfaceRow[] => {
  if (!value || !value.trim()) return [];
  try {
    const parsed = JSON.parse(value);
    if (!Array.isArray(parsed)) return [];
    return parsed.map((item) => ({
      ...createEmptySubinterfaceRow(),
      ...(typeof item === "object" && item ? item : {}),
      flow_control: parseBool(String((item as Record<string, unknown>)?.flow_control ?? ""), false),
      outgoing: parseBool(String((item as Record<string, unknown>)?.outgoing ?? ""), false),
      enabled: parseBool(String((item as Record<string, unknown>)?.enabled ?? ""), true)
    }));
  } catch {
    return [];
  }
};
