import { createPinia, setActivePinia } from "pinia";
import { beforeEach, describe, expect, it, vi } from "vitest";

const getMock = vi.fn();
const postMock = vi.fn();
const patchMock = vi.fn();
const delMock = vi.fn();

vi.mock("../api/client", () => ({
  get: (...args: unknown[]) => getMock(...args),
  post: (...args: unknown[]) => postMock(...args),
  patch: (...args: unknown[]) => patchMock(...args),
  del: (...args: unknown[]) => delMock(...args)
}));

import { useZonesStore } from "./zones";

describe("useZonesStore geometry metric updates", () => {
  beforeEach(() => {
    setActivePinia(createPinia());
    getMock.mockReset();
    postMock.mockReset();
    patchMock.mockReset();
    delMock.mockReset();
  });

  it("replaces areaM2 and centroid from PATCH response when points change", async () => {
    getMock.mockResolvedValueOnce([
      {
        zone_id: "z-1",
        name: "Alpha",
        points: [
          { lat: 0, lon: 0 },
          { lat: 0, lon: 0.01 },
          { lat: 0.01, lon: 0.01 }
        ],
        area_m2: 1000,
        centroid: { lat: 0.003, lon: 0.006 }
      }
    ]);
    patchMock.mockResolvedValueOnce({
      status: "ok",
      updated_at: "2026-12-20T00:00:00Z",
      area_m2: 9999,
      centroid: { lat: 1.5, lon: 2.5 }
    });

    const store = useZonesStore();
    await store.fetchZones();
    await store.updateZone("z-1", {
      points: [
        { lat: 1, lon: 2 },
        { lat: 1, lon: 3 },
        { lat: 2, lon: 3 }
      ]
    });

    expect(store.zones[0].areaM2).toBe(9999);
    expect(store.zones[0].centroid).toEqual({ lat: 1.5, lon: 2.5 });
  });

  it("clears stale areaM2 and centroid when legacy server omits them on points edit", async () => {
    getMock.mockResolvedValueOnce([
      {
        zone_id: "z-1",
        name: "Alpha",
        points: [
          { lat: 0, lon: 0 },
          { lat: 0, lon: 0.01 },
          { lat: 0.01, lon: 0.01 }
        ],
        area_m2: 1000,
        centroid: { lat: 0.003, lon: 0.006 }
      }
    ]);
    patchMock.mockResolvedValueOnce({
      status: "ok",
      updated_at: "2026-12-20T00:00:00Z"
    });

    const store = useZonesStore();
    await store.fetchZones();
    await store.updateZone("z-1", {
      points: [
        { lat: 1, lon: 2 },
        { lat: 1, lon: 3 },
        { lat: 2, lon: 3 }
      ]
    });

    expect(store.zones[0].areaM2).toBeUndefined();
    expect(store.zones[0].centroid).toBeUndefined();
  });
});
