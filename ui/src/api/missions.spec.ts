import { beforeEach, describe, expect, it, vi } from "vitest";
import { reconcileMissionZones } from "./missions";

const putMock = vi.fn();
const delMock = vi.fn();

vi.mock("./client", () => ({
  get: vi.fn(),
  post: vi.fn(),
  patch: vi.fn(),
  put: (...args: unknown[]) => putMock(...args),
  del: (...args: unknown[]) => delMock(...args)
}));

describe("reconcileMissionZones", () => {
  beforeEach(() => {
    putMock.mockReset();
    delMock.mockReset();
  });

  it("uses atomic PUT /zones when supported by the backend", async () => {
    putMock.mockResolvedValueOnce({ uid: "m-1", zones: ["z-keep", "z-new"] });

    const result = await reconcileMissionZones("m-1", ["z-keep", "z-old"], ["z-keep", "z-new"]);

    expect(putMock).toHaveBeenCalledTimes(1);
    expect(putMock).toHaveBeenCalledWith("/api/r3akt/missions/m-1/zones", {
      zone_ids: ["z-keep", "z-new"]
    });
    expect(delMock).not.toHaveBeenCalled();
    expect(result.failures).toEqual([]);
    expect(new Set(result.appliedZoneIds)).toEqual(new Set(["z-keep", "z-new"]));
  });

  it("falls back to legacy per-zone partial failure reconciliation on 405", async () => {
    putMock
      .mockRejectedValueOnce(Object.assign(new Error("Method Not Allowed"), { status: 405 }))
      .mockResolvedValueOnce({});
    delMock.mockRejectedValueOnce(new Error("unlink failed"));

    const result = await reconcileMissionZones("m-1", ["z-old"], ["z-new"]);

    expect(result.failures).toHaveLength(1);
    expect(result.failures[0]).toMatchObject({ zoneId: "z-old", operation: "unlink" });
    // z-new succeeded so it is present; z-old failed to unlink so it remains present
    expect(new Set(result.appliedZoneIds)).toEqual(new Set(["z-old", "z-new"]));
  });

  it("makes no network requests when committed and desired zones are identical", async () => {
    const result = await reconcileMissionZones("m-1", ["z-1", "z-2"], ["z-2", "z-1"]);

    expect(putMock).not.toHaveBeenCalled();
    expect(delMock).not.toHaveBeenCalled();
    expect(result.failures).toEqual([]);
    expect(new Set(result.appliedZoneIds)).toEqual(new Set(["z-1", "z-2"]));
  });
});
