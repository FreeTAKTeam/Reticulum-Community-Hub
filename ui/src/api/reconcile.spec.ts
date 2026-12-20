import { beforeEach, describe, expect, it, vi } from "vitest";

const putMock = vi.fn();
const delMock = vi.fn();

vi.mock("./client", () => ({
  get: vi.fn(),
  post: vi.fn(),
  patch: vi.fn(),
  put: (...args: unknown[]) => putMock(...args),
  del: (...args: unknown[]) => delMock(...args)
}));

import { reconcileMissionZones } from "./missions";
import { reconcileTeamMemberClients } from "./teams";

describe("atomic reconciliation API wrappers", () => {
  beforeEach(() => {
    putMock.mockReset();
    delMock.mockReset();
  });

  it("reconcileMissionZones prefers atomic PUT /zones", async () => {
    putMock.mockResolvedValueOnce({ uid: "m-1", zones: ["z-2", "z-3"] });

    const result = await reconcileMissionZones("m-1", ["z-1"], ["z-2", "z-3"]);

    expect(putMock).toHaveBeenCalledTimes(1);
    expect(putMock).toHaveBeenCalledWith("/api/r3akt/missions/m-1/zones", { zone_ids: ["z-2", "z-3"] });
    expect(delMock).not.toHaveBeenCalled();
    expect(result).toEqual({ appliedZoneIds: ["z-2", "z-3"], failures: [] });
  });

  it("reconcileMissionZones falls back to legacy per-zone calls on 405", async () => {
    putMock
      .mockRejectedValueOnce(Object.assign(new Error("Method Not Allowed"), { status: 405 }))
      .mockResolvedValueOnce({});
    delMock.mockResolvedValueOnce({});

    const result = await reconcileMissionZones("m-1", ["z-1"], ["z-2"]);

    expect(putMock).toHaveBeenNthCalledWith(1, "/api/r3akt/missions/m-1/zones", { zone_ids: ["z-2"] });
    expect(putMock).toHaveBeenNthCalledWith(2, "/api/r3akt/missions/m-1/zones/z-2");
    expect(delMock).toHaveBeenCalledWith("/api/r3akt/missions/m-1/zones/z-1");
    expect(result).toEqual({ appliedZoneIds: ["z-2"], failures: [] });
  });

  it("reconcileMissionZones keeps committed zones intact on 400 error without fallback", async () => {
    const err = Object.assign(new Error("Zone not found"), { status: 400 });
    putMock.mockRejectedValueOnce(err);

    const result = await reconcileMissionZones("m-1", ["z-1"], ["z-2"]);

    expect(putMock).toHaveBeenCalledTimes(1);
    expect(delMock).not.toHaveBeenCalled();
    expect(result.appliedZoneIds).toEqual(["z-1"]);
    expect(result.failures).toHaveLength(1);
    expect(result.failures[0].error).toBe(err);
  });

  it("reconcileTeamMemberClients prefers atomic PUT /clients", async () => {
    putMock.mockResolvedValueOnce({ uid: "tm-1", client_identities: ["c-1", "c-2"] });

    await reconcileTeamMemberClients("tm-1", [" C-1 ", "c-2", "c-1"], ["c-old"]);

    expect(putMock).toHaveBeenCalledTimes(1);
    expect(putMock).toHaveBeenCalledWith("/api/r3akt/team-members/tm-1/clients", {
      client_identities: ["c-1", "c-2"]
    });
    expect(delMock).not.toHaveBeenCalled();
  });

  it("reconcileTeamMemberClients falls back to legacy per-client calls on 405", async () => {
    putMock
      .mockRejectedValueOnce(Object.assign(new Error("Method Not Allowed"), { status: 405 }))
      .mockResolvedValueOnce({});
    delMock.mockResolvedValueOnce({});

    await reconcileTeamMemberClients("tm-1", ["c-2"], ["c-1"]);

    expect(putMock).toHaveBeenNthCalledWith(1, "/api/r3akt/team-members/tm-1/clients", {
      client_identities: ["c-2"]
    });
    expect(putMock).toHaveBeenNthCalledWith(2, "/api/r3akt/team-members/tm-1/clients/c-2");
    expect(delMock).toHaveBeenCalledWith("/api/r3akt/team-members/tm-1/clients/c-1");
  });
});
