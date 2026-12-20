import { describe, expect, it } from "vitest";
import {
  formatCountdownSegment,
  formatDomainEventMessage,
  fromDatetimeLocalValue,
  joinCommaSeparated,
  resolveTeamMemberIdentity,
  splitCommaSeparated,
  toAuditTypeLabel,
  toOptionalInteger
} from "./mission-formatting";

describe("mission-formatting utilities", () => {
  it("handles comma-separated lists and optional integers", () => {
    expect(splitCommaSeparated(" alpha, , beta ,gamma ")).toEqual(["alpha", "beta", "gamma"]);
    expect(joinCommaSeparated(["a", "b"])).toBe("a, b");
    expect(joinCommaSeparated([])).toBe("");
    expect(toOptionalInteger(" 42.9 ")).toBe(42);
    expect(toOptionalInteger(" ")).toBeNull();
    expect(toOptionalInteger("abc")).toBeNull();
  });

  it("formats countdown segments, audit labels, and datetime values", () => {
    expect(formatCountdownSegment(5)).toBe("05");
    expect(formatCountdownSegment(-3)).toBe("00");
    expect(toAuditTypeLabel("mission.change/add")).toBe("MISSION_CHANGE_ADD");
    expect(toAuditTypeLabel("")).toBe("ACTIVITY");
    expect(fromDatetimeLocalValue("")).toBeNull();
    expect(fromDatetimeLocalValue("2026-06-01T12:00:00Z")).toBe("2026-06-01T12:00:00.000Z");
  });

  it("formats domain event messages and resolves member identities", () => {
    expect(formatDomainEventMessage({ payload: { name: "Alpha" } })).toBe("Alpha");
    expect(formatDomainEventMessage({ payload: { checklist_uid: "chk-1" } })).toBe("Checklist chk-1");
    expect(formatDomainEventMessage({ event_type: "mission.updated" })).toBe("mission.updated");
    expect(resolveTeamMemberIdentity({ rns_identity: "id-1", client_identities: ["c-1"] })).toBe("id-1");
    expect(resolveTeamMemberIdentity({ client_identities: ["c-2"] })).toBe("c-2");
  });
});
