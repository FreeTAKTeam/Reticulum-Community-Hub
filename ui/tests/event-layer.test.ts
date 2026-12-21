import { createApp, h, nextTick, type App } from "vue";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { Map as MapLibreMap } from "maplibre-gl";
import EventLayer from "../src/components/map/EventLayer.vue";

const { get } = vi.hoisted(() => ({ get: vi.fn() }));
vi.mock("../src/api/client", () => ({ get, post: vi.fn(), put: vi.fn(), del: vi.fn(), patch: vi.fn() }));

let app: App | undefined;
afterEach(() => { app?.unmount(); app = undefined; vi.clearAllMocks(); });

describe("EventLayer", () => {
  it("draws events from the bare array the log-entries endpoint returns", async () => {
    get.mockResolvedValue([
      { entry_uid: "e1", content: "MECP/1/P06", latitude: 43.9672, longitude: -66.126367, mecp: { valid: true, severity_status: "yellow" } },
      { entry_uid: "e2", content: "no position", mecp: null }
    ]);
    const addSource = vi.fn();
    const map = {
      isStyleLoaded: () => true, getSource: () => undefined, getLayer: () => undefined, getZoom: () => 10,
      addSource, addLayer: vi.fn(), hasImage: () => false, addImage: vi.fn(), on: vi.fn(), off: vi.fn(), removeLayer: vi.fn(), removeSource: vi.fn()
    } as unknown as MapLibreMap;

    app = createApp({ render: () => h(EventLayer, { map }) });
    app.mount(document.createElement("div"));
    await vi.waitFor(() => expect(addSource).toHaveBeenCalled());
    await nextTick();

    const features = addSource.mock.calls.at(-1)?.[1].data.features;
    expect(features).toHaveLength(1);
    expect(features[0].geometry.coordinates).toEqual([-66.126367, 43.9672]);
  });

  it("adds the layer once the style is ready instead of skipping it while icons load", async () => {
    get.mockResolvedValue([{ entry_uid: "e1", content: "x", latitude: 43.9, longitude: -66.1, mecp: null }]);
    let styleReady = false;
    const idle: Array<() => void> = [];
    const addSource = vi.fn(() => { if (!styleReady) throw new Error("Style is not done loading."); });
    const map = {
      isStyleLoaded: () => false, getSource: () => undefined, getLayer: () => undefined, getStyle: () => ({ layers: [] }), getZoom: () => 10,
      addSource, addLayer: vi.fn(), hasImage: () => false, addImage: vi.fn(), on: vi.fn(), off: vi.fn(), once: (_: string, handler: () => void) => { idle.push(handler); },
      removeLayer: vi.fn(), removeSource: vi.fn(), moveLayer: vi.fn()
    } as unknown as MapLibreMap;

    app = createApp({ render: () => h(EventLayer, { map }) });
    app.mount(document.createElement("div"));
    await vi.waitFor(() => expect(idle).toHaveLength(1));
    styleReady = true;
    idle.shift()?.();
    expect(addSource).toHaveBeenLastCalledWith("rch-events", expect.objectContaining({ type: "geojson" }));
    expect((map.addLayer as ReturnType<typeof vi.fn>).mock.calls.map((call) => call[0].id)).toEqual([
      "rch-events-selected", "rch-events-clusters", "rch-events-cluster-count", "rch-events-point"
    ]);
  });

  it("folds events when zoomed out, like operator markers, keeping the most severe colour", async () => {
    get.mockResolvedValue([{ entry_uid: "e1", content: "x", latitude: 43.9, longitude: -66.1, mecp: { valid: true, severity_status: "red" } }]);
    const addSource = vi.fn();
    const addLayer = vi.fn();
    const map = {
      isStyleLoaded: () => true, getSource: () => undefined, getLayer: () => undefined, getZoom: () => 5,
      addSource, addLayer, hasImage: () => false, addImage: vi.fn(), on: vi.fn(), off: vi.fn(), removeLayer: vi.fn(), removeSource: vi.fn()
    } as unknown as MapLibreMap;

    app = createApp({ render: () => h(EventLayer, { map }) });
    app.mount(document.createElement("div"));
    await vi.waitFor(() => expect(addSource).toHaveBeenCalled());

    const spec = addSource.mock.calls.at(-1)?.[1];
    expect(spec).toMatchObject({ cluster: true, clusterMaxZoom: 12, clusterRadius: 140, clusterProperties: { rank: ["min", ["get", "rank"]] } });
    expect(spec.data.features[0].properties).toMatchObject({ severity: "mayday", rank: 0 });
    const layers = Object.fromEntries(addLayer.mock.calls.map((call) => [call[0].id, call[0]]));
    expect(layers["rch-events-clusters"].filter).toEqual(["has", "point_count"]);
    expect(layers["rch-events-point"].filter).toEqual(["!", ["has", "point_count"]]);
    // Clicking a folded group zooms in, and the fold radius follows the zoom.
    const bound = (map.on as ReturnType<typeof vi.fn>).mock.calls.map((call) => call.slice(0, 2).join(" "));
    expect(bound).toEqual(expect.arrayContaining(["click rch-events-clusters", "click rch-events-point"]));
    expect((map.on as ReturnType<typeof vi.fn>).mock.calls.some((call) => call[0] === "zoomend")).toBe(true);
  });

  it("rebuilds the source when the zoom changes the fold radius", async () => {
    get.mockResolvedValue([{ entry_uid: "e1", content: "x", latitude: 43.9, longitude: -66.1, mecp: null }]);
    const sources = new Map<string, unknown>();
    const layers = new Set<string>();
    let zoom = 5;
    const handlers: Record<string, () => void> = {};
    const addSource = vi.fn((id: string) => { sources.set(id, { setData: vi.fn() }); });
    const map = {
      isStyleLoaded: () => true, getSource: (id: string) => sources.get(id), getLayer: (id: string) => layers.has(id) || undefined,
      getZoom: () => zoom, getStyle: () => ({ layers: [...layers].map((id) => ({ id })) }), moveLayer: vi.fn(),
      addSource, addLayer: vi.fn((layer: { id: string }) => { layers.add(layer.id); }),
      removeLayer: vi.fn((id: string) => { layers.delete(id); }), removeSource: vi.fn((id: string) => { sources.delete(id); }),
      hasImage: () => true, addImage: vi.fn(), on: vi.fn((type: string, ...rest: unknown[]) => {
        if (rest.length === 1) handlers[type] = rest[0] as () => void;
      }), off: vi.fn()
    } as unknown as MapLibreMap;

    app = createApp({ render: () => h(EventLayer, { map }) });
    app.mount(document.createElement("div"));
    await vi.waitFor(() => expect(addSource).toHaveBeenCalledTimes(1));
    expect(addSource.mock.calls[0][1].clusterRadius).toBe(140);

    zoom = 13;
    handlers.zoomend();
    expect(addSource).toHaveBeenCalledTimes(2);
    expect(addSource.mock.calls[1][1].clusterRadius).toBe(35);
    // The click handlers stay bound once; re-adding the layers does not double them.
    const clicks = (map.on as ReturnType<typeof vi.fn>).mock.calls.filter((call) => call[0] === "click");
    expect(clicks).toHaveLength(2);
  });
});
