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

  it("links added zones, unlinks removed zones, and skips unchanged ones", async () => {
    putMock.mockResolvedValue({});
    delMock.mockResolvedValue({});

    const result = await reconcileMissionZones("m-1", ["z-keep", "z-old"], ["z-keep", "z-new"]);

    expect(putMock).toHaveBeenCalledTimes(1);
    expect(putMock).toHaveBeenCalledWith(expect.stringContaining("/m-1/zones/z-new"));
    expect(delMock).toHaveBeenCalledTimes(1);
    expect(delMock).toHaveBeenCalledWith(expect.stringContaining("/m-1/zones/z-old"));
    expect(result.failures).toEqual([]);
    expect(new Set(result.appliedZoneIds)).toEqual(new Set(["z-keep", "z-new"]));
  });

  it("reconciles partial failures accurately without claiming unapplied changes succeeded", async () => {
    putMock.mockResolvedValueOnce({});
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
