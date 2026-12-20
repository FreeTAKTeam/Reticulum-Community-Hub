import { describe, expect, it } from "vitest";
import {
  formatMetadata,
  parseOptionalNumber,
  parseRoutingEntries,
  remPeerCapabilitiesLabel,
  remPeerDisplayName,
  splitCsv,
  toCsv
} from "./routing-directory";

describe("routing-directory utilities", () => {
  it("parses REM peer callsigns and capabilities", () => {
    const peer = {
      identity: "abcdef1234567890",
      display_name: "name=Bravo-1;role=ops",
      announce_capabilities: ["r3akt", "emergencymessages", "telemetry"]
    };
    expect(remPeerDisplayName(peer)).toBe("Bravo-1");
    expect(remPeerCapabilitiesLabel(peer)).toBe("R3AKT, Emergency Messages, Telemetry");
  });

  it("parses routing payloads in array and wrapped object formats", () => {
    expect(parseRoutingEntries(["dest-1"])).toEqual([{ destination: "dest-1", identity: "dest-1" }]);
    expect(
      parseRoutingEntries({
        routes: [{ destination_hash: "d1", identity_hash: "i1", display_name: "Node 1" }]
      })
    ).toEqual([{ destination: "d1", identity: "i1", displayName: "Node 1" }]);
  });

  it("formats metadata and handles CSV / optional numbers", () => {
    expect(toCsv(["a", " b "])).toBe("a,b");
    expect(splitCsv(" a , , b ")).toEqual(["a", "b"]);
    expect(parseOptionalNumber("145.5")).toBe(145.5);
    expect(parseOptionalNumber("")).toBeNull();
    expect(formatMetadata({ role: "lead", tags: ["a", "b"] })).toBe("role:lead / tags:a,b");
    expect(formatMetadata(undefined)).toBe("-");
  });
});
