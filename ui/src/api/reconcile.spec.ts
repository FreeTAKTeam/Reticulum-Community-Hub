import { beforeEach, describe, expect, it, vi } from "vitest";

const postMock = vi.fn();
const putMock = vi.fn();
const delMock = vi.fn();
const requestMock = vi.fn();

vi.mock("./client", async (importOriginal) => {
  const actual = await importOriginal<typeof import("./client")>();
  return {
    ...actual,
    get: vi.fn(),
    post: (...args: unknown[]) => postMock(...args),
    patch: vi.fn(),
    put: (...args: unknown[]) => putMock(...args),
    del: (...args: unknown[]) => delMock(...args),
    request: (...args: unknown[]) => requestMock(...args)
  };
});

import { assignMissionTaskWithAsset, reconcileMissionZones } from "./missions";
import { applyRightsBatch } from "./rights";
import { reconcileTeamMemberClients } from "./teams";

describe("atomic reconciliation API wrappers", () => {
  beforeEach(() => {
    postMock.mockReset();
    putMock.mockReset();
    delMock.mockReset();
    requestMock.mockReset();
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

  it("applyRightsBatch prefers atomic POST /api/r3akt/rights/batch", async () => {
    postMock.mockResolvedValueOnce({ applied_mission_access: [{}], applied_grants: [{}] });

    await applyRightsBatch({
      mission_access_changes: [
        {
          action: "assign",
          mission_uid: "m-1",
          subject_type: "team_member",
          subject_id: "tm-1",
          role: "MISSION_OWNER"
        }
      ],
      grant_changes: [
        {
          action: "grant",
          subject_type: "team_member",
          subject_id: "tm-1",
          operation: "mission.registry.log.read",
          scope_type: "mission",
          scope_id: "m-1"
        }
      ]
    });

    expect(postMock).toHaveBeenCalledTimes(1);
    expect(postMock).toHaveBeenCalledWith("/api/r3akt/rights/batch", expect.any(Object));
    expect(putMock).not.toHaveBeenCalled();
    expect(requestMock).not.toHaveBeenCalled();
  });

  it("applyRightsBatch falls back to legacy PUT/DELETE calls on 404", async () => {
    postMock.mockRejectedValueOnce(Object.assign(new Error("Not Found"), { status: 404 }));
    putMock.mockResolvedValue({});
    requestMock.mockResolvedValue(undefined);

    await applyRightsBatch({
      mission_access_changes: [
        {
          action: "revoke",
          mission_uid: "m-1",
          subject_type: "team_member",
          subject_id: "tm-1"
        }
      ],
      grant_changes: [
        {
          action: "grant",
          subject_type: "team_member",
          subject_id: "tm-1",
          operation: "mission.registry.log.read",
          scope_type: "global"
        }
      ]
    });

    expect(requestMock).toHaveBeenCalledWith("/api/r3akt/rights/mission-access", expect.objectContaining({ method: "DELETE" }));
    expect(putMock).toHaveBeenCalledWith("/api/r3akt/rights/grants", expect.objectContaining({ operation: "mission.registry.log.read" }));
  });

  it("assignMissionTaskWithAsset prefers atomic POST /api/r3akt/assignments/assign", async () => {
    postMock.mockResolvedValueOnce({
      asset: { asset_uid: "a-1", name: "ASSET-1" },
      assignment: { assignment_uid: "asgn-1", assets: ["a-1"] }
    });

    const result = await assignMissionTaskWithAsset({
      mission_uid: "m-1",
      task_uid: "t-1",
      team_member_uid: "tm-1",
      team_member_rns_identity: "aa11",
      default_asset_name: "ASSET-1"
    });

    expect(postMock).toHaveBeenCalledTimes(1);
    expect(postMock).toHaveBeenCalledWith("/api/r3akt/assignments/assign", expect.objectContaining({ mission_uid: "m-1" }));
    expect(result.asset?.asset_uid).toBe("a-1");
    expect(result.assignment.assignment_uid).toBe("asgn-1");
  });

  it("assignMissionTaskWithAsset falls back to legacy 2-step asset+assignment on 404", async () => {
    postMock
      .mockRejectedValueOnce(Object.assign(new Error("Not Found"), { status: 404 }))
      .mockResolvedValueOnce({ asset_uid: "a-legacy", name: "ASSET-LEGACY" })
      .mockResolvedValueOnce({ assignment_uid: "asgn-legacy", assets: ["a-legacy"] });

    const result = await assignMissionTaskWithAsset({
      mission_uid: "m-1",
      task_uid: "t-1",
      team_member_uid: "tm-1",
      team_member_rns_identity: "aa11",
      default_asset_name: "ASSET-LEGACY"
    });

    expect(postMock).toHaveBeenNthCalledWith(1, "/api/r3akt/assignments/assign", expect.any(Object));
    expect(postMock).toHaveBeenNthCalledWith(2, "/api/r3akt/assets", expect.objectContaining({ name: "ASSET-LEGACY" }));
    expect(postMock).toHaveBeenNthCalledWith(3, "/api/r3akt/assignments", expect.objectContaining({ assets: ["a-legacy"] }));
    expect(result.asset?.asset_uid).toBe("a-legacy");
    expect(result.assignment.assignment_uid).toBe("asgn-legacy");
  });

  it("assignMissionTaskWithAsset does NOT fall back on Rust domain 404 (no orphaned asset)", async () => {
    const domain404 = Object.assign(new Error("Checklist task 'missing' not found"), {
      status: 404,
      body: { detail: "Checklist task 'missing' not found" }
    });
    postMock.mockRejectedValueOnce(domain404);

    await expect(
      assignMissionTaskWithAsset({
        mission_uid: "m-1",
        task_uid: "missing",
        team_member_uid: "tm-1",
        team_member_rns_identity: "aa11",
        default_asset_name: "SHOULD-NOT-EXIST"
      })
    ).rejects.toBe(domain404);

    expect(postMock).toHaveBeenCalledTimes(1);
  });

  it("applyRightsBatch does NOT fall back on Rust domain 404", async () => {
    const domain404 = Object.assign(new Error("Mission 'missing' not found"), {
      status: 404,
      body: { detail: "Mission 'missing' not found" }
    });
    postMock.mockRejectedValueOnce(domain404);

    await expect(
      applyRightsBatch({
        mission_access_changes: [
          {
            action: "assign",
            mission_uid: "missing",
            subject_type: "team_member",
            subject_id: "tm-1",
            role: "MISSION_OWNER"
          }
        ],
        grant_changes: []
      })
    ).rejects.toBe(domain404);

    expect(postMock).toHaveBeenCalledTimes(1);
    expect(putMock).not.toHaveBeenCalled();
    expect(requestMock).not.toHaveBeenCalled();
  });
});
