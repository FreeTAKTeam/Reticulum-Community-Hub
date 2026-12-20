import { ref, shallowRef } from "vue";
import { describe, expect, it, vi } from "vitest";
import type * as maplibregl from "maplibre-gl";
import { useMapZoneVertexEditor } from "./useMapZoneEditor";

const makeFakeMap = () => {
  const listeners = new Map<string, Set<(...args: unknown[]) => void>>();
  const canvasListeners = new Map<string, Set<(...args: unknown[]) => void>>();
  const canvas = {
    style: { cursor: "" },
    addEventListener: vi.fn((event: string, fn: (...args: unknown[]) => void) => {
      if (!canvasListeners.has(event)) canvasListeners.set(event, new Set());
      canvasListeners.get(event)!.add(fn);
    }),
    removeEventListener: vi.fn((event: string, fn: (...args: unknown[]) => void) => {
      canvasListeners.get(event)?.delete(fn);
    })
  };
  const map = {
    getCanvas: () => canvas,
    dragPan: { enable: vi.fn(), disable: vi.fn() },
    on: vi.fn((event: string, fn: (...args: unknown[]) => void) => {
      if (!listeners.has(event)) listeners.set(event, new Set());
      listeners.get(event)!.add(fn);
    }),
    once: vi.fn((event: string, fn: (...args: unknown[]) => void) => {
      if (!listeners.has(event)) listeners.set(event, new Set());
      listeners.get(event)!.add(fn);
    }),
    off: vi.fn((event: string, fn: (...args: unknown[]) => void) => {
      listeners.get(event)?.delete(fn);
    }),
    queryRenderedFeatures: vi.fn(() => []),
    emit: (event: string, payload: unknown) => {
      for (const fn of [...(listeners.get(event) ?? [])]) fn(payload);
    }
  };
  return { map, canvas };
};

describe("useMapZoneVertexEditor", () => {
  it("drags a vertex, cleans up listeners on stop, inserts midpoints, and enforces >=3 vertices", () => {
    const { map, canvas } = makeFakeMap();
    const mapInstance = shallowRef<maplibregl.Map | null>(map as unknown as maplibregl.Map);
    const zoneEditingId = ref("z-1");
    const zoneEditingPoints = ref([
      { lat: 10, lon: 20 },
      { lat: 11, lon: 20 },
      { lat: 11, lon: 21 }
    ]);
    const zoneDraggingVertexIndex = ref<number | null>(null);
    const renderZones = vi.fn();
    const pushToast = vi.fn();

    const editor = useMapZoneVertexEditor({
      mapInstance,
      zoneEditingId,
      zoneEditingPoints,
      zoneDraggingVertexIndex,
      renderZones,
      pushToast
    });

    // Start dragging vertex 1
    editor.startZoneVertexDrag({
      originalEvent: { button: 0, preventDefault: vi.fn(), stopPropagation: vi.fn() },
      features: [{ properties: { index: 1 } }],
      point: { x: 0, y: 0 },
      preventDefault: vi.fn()
    } as unknown as maplibregl.MapLayerMouseEvent);

    expect(zoneDraggingVertexIndex.value).toBe(1);
    expect(map.dragPan.disable).toHaveBeenCalledTimes(1);
    expect(canvas.style.cursor).toBe("move");

    map.emit("mousemove", { lngLat: { lat: 12.5, lng: 22.5 } });
    expect(zoneEditingPoints.value[1]).toEqual({ lat: 12.5, lon: 22.5 });
    expect(renderZones).toHaveBeenCalled();

    // Stop drag restores map state
    editor.stopZoneVertexDrag();
    expect(zoneDraggingVertexIndex.value).toBeNull();
    expect(map.dragPan.enable).toHaveBeenCalledTimes(1);
    expect(canvas.style.cursor).toBe("");

    // Deleting a vertex when only 3 remain is blocked with warning
    editor.handleZoneVertexContextMenu({
      originalEvent: { preventDefault: vi.fn() },
      features: [{ properties: { index: 0 } }],
      preventDefault: vi.fn()
    } as unknown as maplibregl.MapLayerMouseEvent);
    expect(zoneEditingPoints.value).toHaveLength(3);
    expect(pushToast).toHaveBeenCalledWith("A zone must keep at least 3 points.", "warning");

    // Inserting a midpoint adds a 4th vertex, then deleting succeeds
    editor.handleZoneMidpointClick({
      features: [{ properties: { edge_index: 0 } }],
      lngLat: { lat: 10.5, lng: 20.5 }
    } as unknown as maplibregl.MapLayerMouseEvent);
    expect(zoneEditingPoints.value).toHaveLength(4);
    expect(zoneEditingPoints.value[1]).toEqual({ lat: 10.5, lon: 20.5 });

    editor.handleZoneVertexContextMenu({
      originalEvent: { preventDefault: vi.fn() },
      features: [{ properties: { index: 1 } }],
      preventDefault: vi.fn()
    } as unknown as maplibregl.MapLayerMouseEvent);
    expect(zoneEditingPoints.value).toHaveLength(3);
  });
});
