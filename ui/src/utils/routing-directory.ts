import type { RemPeerEntry } from "../types/api";
import { resolveIdentityLabel } from "./identity";
import { toStringList } from "./records";

export interface RoutingEntry {
  destination: string;
  identity: string;
  displayName?: string;
}

export const remPeerCallsignFromText = (value?: string): string | undefined => {
  const text = String(value ?? "").trim();
  if (!text) return undefined;
  const match = text.match(/(?:^|[;,])\s*name\s*=\s*([^;,]+)/i);
  return match?.[1]?.trim() || undefined;
};

export const remPeerCallsign = (peer: RemPeerEntry): string | undefined => {
  const displayCallsign = remPeerCallsignFromText(peer.display_name);
  if (displayCallsign) return displayCallsign;
  return toStringList(peer.announce_capabilities)
    .map(remPeerCallsignFromText)
    .find((value): value is string => Boolean(value));
};

export const remPeerDisplayName = (peer: RemPeerEntry): string => {
  const callsign = remPeerCallsign(peer);
  if (callsign) return callsign;
  const displayName = String(peer.display_name ?? "").trim();
  if (displayName && !displayName.includes(";") && !displayName.includes(",")) {
    return displayName;
  }
  return resolveIdentityLabel(undefined, peer.identity);
};

export const remPeerCapabilityLabel = (capability: string): string => {
  const normalized = capability.trim().toLowerCase();
  if (normalized === "r3akt") return "R3AKT";
  if (normalized === "emergencymessages") return "Emergency Messages";
  if (normalized === "telemetry") return "Telemetry";
  return capability.trim();
};

export const remPeerCapabilities = (peer: RemPeerEntry): string[] =>
  toStringList(peer.announce_capabilities)
    .filter((capability) => !remPeerCallsignFromText(capability))
    .map(remPeerCapabilityLabel);

export const remPeerCapabilitiesLabel = (peer: RemPeerEntry): string => remPeerCapabilities(peer).join(", ") || "-";

export const toCsv = (value: unknown): string => toStringList(value).join(",");

export const splitCsv = (value: string): string[] =>
  value
    .split(",")
    .map((item) => item.trim())
    .filter((item) => item.length > 0);

export const parseOptionalNumber = (value: string): number | null => {
  const text = value.trim();
  if (!text) return null;
  const numeric = Number(text);
  return Number.isFinite(numeric) ? numeric : null;
};

const normalizeRoutingValue = (value: unknown): string => {
  if (typeof value === "string") return value;
  if (value === null || value === undefined) return "";
  try {
    return JSON.stringify(value);
  } catch {
    return String(value);
  }
};

const normalizeRoutingText = (value: unknown): string => normalizeRoutingValue(value).trim();

const pickRoutingText = (source: Record<string, unknown>, keys: string[]): string => {
  for (const key of keys) {
    if (!(key in source)) continue;
    const value = normalizeRoutingText(source[key]);
    if (value) return value;
  }
  return "";
};

export const parseRoutingEntry = (entry: unknown): RoutingEntry | null => {
  if (typeof entry === "string" || !entry || typeof entry !== "object") {
    const value = normalizeRoutingText(entry);
    return value ? { destination: value, identity: value } : null;
  }
  const source = entry as Record<string, unknown>;
  const destination = pickRoutingText(source, [
    "destination",
    "Destination",
    "destination_hash",
    "destinationHash",
    "lxmf_destination",
    "lxmfDestination"
  ]);
  const identity = pickRoutingText(source, [
    "identity",
    "Identity",
    "identity_hash",
    "identityHash",
    "source_identity",
    "sourceIdentity"
  ]);
  const displayName = pickRoutingText(source, [
    "display_name",
    "displayName",
    "name",
    "label",
    "human_readable_name",
    "humanReadableName"
  ]);
  const resolvedDestination = destination || identity;
  if (!resolvedDestination) return null;
  return {
    destination: resolvedDestination,
    identity: identity || resolvedDestination,
    displayName: displayName || undefined
  };
};

export const parseRoutingEntries = (payload: unknown): RoutingEntry[] => {
  let entries: unknown[] = [];
  if (Array.isArray(payload)) {
    entries = payload;
  } else if (payload && typeof payload === "object") {
    const source = payload as Record<string, unknown>;
    for (const candidate of [source.destinations, source.routes, source.items]) {
      if (Array.isArray(candidate)) {
        entries = candidate;
        break;
      }
    }
  }
  return entries
    .map((entry) => parseRoutingEntry(entry))
    .filter((entry): entry is RoutingEntry => entry !== null);
};

export const formatMetadataValue = (value: unknown): string => {
  if (value === null || value === undefined) return "-";
  if (Array.isArray(value)) return value.map(formatMetadataValue).join(",");
  if (typeof value === "object") {
    const parts = Object.entries(value as Record<string, unknown>)
      .slice(0, 3)
      .map(([nestedKey, nestedValue]) => `${nestedKey}=${formatMetadataValue(nestedValue)}`);
    return parts.length ? parts.join(",") : "-";
  }
  return String(value);
};

export const formatMetadata = (metadata?: Record<string, unknown>): string => {
  if (!metadata) return "-";
  const parts = Object.entries(metadata)
    .slice(0, 3)
    .map(([key, value]) => `${key}:${formatMetadataValue(value)}`);
  return parts.length ? parts.join(" / ") : "-";
};
