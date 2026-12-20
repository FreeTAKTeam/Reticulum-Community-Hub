import type { Ref } from "vue";
import type * as maplibregl from "maplibre-gl";
import type { GeoPoint } from "../../utils/geometry";

export interface UseMapZoneVertexEditorOptions {
  mapInstance: Ref<maplibregl.Map | null>;
  zoneEditingId: Ref<string>;
  zoneEditingPoints: Ref<GeoPoint[]>;
  zoneDraggingVertexIndex: Ref<number | null>;
  renderZones: () => void;
  pushToast: (message: string, tone: "success" | "warning" | "error" | "info" | "danger") => void;
}

export const useMapZoneVertexEditor = (options: UseMapZoneVertexEditorOptions) => {
  const {
    mapInstance,
    zoneEditingId,
    zoneEditingPoints,
    zoneDraggingVertexIndex,
    renderZones,
    pushToast
  } = options;

  const handleZoneVertexDrag = (event: maplibregl.MapMouseEvent) => {
    const index = zoneDraggingVertexIndex.value;
    if (index === null || !zoneEditingId.value) return;
    const next = [...zoneEditingPoints.value];
    next[index] = { lat: event.lngLat.lat, lon: event.lngLat.lng };
    zoneEditingPoints.value = next;
    renderZones();
  };

  const stopZoneVertexDrag = () => {
    const map = mapInstance.value;
    if (!map) {
      zoneDraggingVertexIndex.value = null;
      return;
    }
    map.off("mousemove", handleZoneVertexDrag);
    map.getCanvas().removeEventListener("mouseleave", stopZoneVertexDrag);
    map.dragPan.enable();
    map.getCanvas().style.cursor = "";
    zoneDraggingVertexIndex.value = null;
  };

  const startZoneVertexDrag = (event: maplibregl.MapLayerMouseEvent) => {
    const map = mapInstance.value;
    if (!zoneEditingId.value || !map) return;
    const pointerEvent = event.originalEvent as MouseEvent | undefined;
    if (pointerEvent && pointerEvent.button !== 0) return;
    const feature =
      event.features?.[0] ??
      map.queryRenderedFeatures([event.point.x, event.point.y], {
        layers: ["zone-handle-hit", "zone-handle-vertices"]
      })[0];
    const rawIndex = feature?.properties?.index;
    const index = Number(rawIndex);
    if (!Number.isInteger(index) || index < 0 || index >= zoneEditingPoints.value.length) return;
    event.preventDefault();
    pointerEvent?.preventDefault?.();
    pointerEvent?.stopPropagation?.();
    zoneDraggingVertexIndex.value = index;
    map.dragPan.disable();
    map.getCanvas().style.cursor = "move";
    map.on("mousemove", handleZoneVertexDrag);
    map.once("mouseup", stopZoneVertexDrag);
    map.getCanvas().addEventListener("mouseleave", stopZoneVertexDrag, { once: true });
  };

  const handleZoneMidpointClick = (event: maplibregl.MapLayerMouseEvent) => {
    if (!zoneEditingId.value) return;
    const feature = event.features?.[0];
    const edgeIndex = Number(feature?.properties?.edge_index);
    if (!Number.isInteger(edgeIndex) || edgeIndex < 0) return;
    const next = [...zoneEditingPoints.value];
    const insertAt = Math.min(next.length, edgeIndex + 1);
    next.splice(insertAt, 0, { lat: event.lngLat.lat, lon: event.lngLat.lng });
    zoneEditingPoints.value = next;
    renderZones();
  };

  const handleZoneVertexContextMenu = (event: maplibregl.MapLayerMouseEvent) => {
    if (!zoneEditingId.value) return;
    const feature = event.features?.[0];
    const index = Number(feature?.properties?.index);
    if (!Number.isInteger(index) || index < 0) return;
    event.preventDefault();
    (event.originalEvent as MouseEvent | undefined)?.preventDefault?.();
    if (zoneEditingPoints.value.length <= 3) {
      pushToast("A zone must keep at least 3 points.", "warning");
      return;
    }
    const next = [...zoneEditingPoints.value];
    next.splice(index, 1);
    zoneEditingPoints.value = next;
    renderZones();
  };

  return {
    startZoneVertexDrag,
    stopZoneVertexDrag,
    handleZoneMidpointClick,
    handleZoneVertexContextMenu
  };
};
