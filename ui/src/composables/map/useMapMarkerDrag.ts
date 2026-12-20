import type { Ref } from "vue";
import type * as maplibregl from "maplibre-gl";

export interface UseMapMarkerDragOptions {
  mapInstance: Ref<maplibregl.Map | null>;
  markerMoveArmId: Ref<string | null>;
  draggingMarkerId: Ref<string | null>;
  draggingMarkerOrigin: Ref<{ lat: number; lon: number } | null>;
  dragPositions: Ref<Map<string, { lat: number; lon: number }>>;
  findMarkerById: (markerId: string) => { id: string; lat: number; lon: number } | undefined;
  updateMarkerPosition: (markerId: string, lat: number, lon: number) => Promise<unknown>;
  closeMarkerRadialMenu: () => void;
  closeMarkerCompass: () => void;
  clearHoveredOperatorMarker: () => void;
  renderOperatorMarkers: () => void;
  syncMarkerInteractionAnchors: () => void;
  pushToast: (message: string, tone: "success" | "warning" | "error" | "info" | "danger") => void;
}

export const useMapMarkerDrag = (options: UseMapMarkerDragOptions) => {
  const {
    mapInstance,
    markerMoveArmId,
    draggingMarkerId,
    draggingMarkerOrigin,
    dragPositions,
    findMarkerById,
    updateMarkerPosition,
    closeMarkerRadialMenu,
    closeMarkerCompass,
    clearHoveredOperatorMarker,
    renderOperatorMarkers,
    syncMarkerInteractionAnchors,
    pushToast
  } = options;

  const handleMarkerDrag = (event: maplibregl.MapMouseEvent) => {
    if (!draggingMarkerId.value) return;
    dragPositions.value.set(draggingMarkerId.value, {
      lat: event.lngLat.lat,
      lon: event.lngLat.lng
    });
    renderOperatorMarkers();
  };

  const commitMarkerMove = async (markerId: string, target: { lat: number; lon: number }) => {
    try {
      await updateMarkerPosition(markerId, target.lat, target.lon);
    } catch (error) {
      console.warn(`Unable to move marker ${markerId}`, error);
      const detail = error instanceof Error && error.message ? `: ${error.message}` : "";
      pushToast(`Unable to move marker${detail}`, "danger");
    } finally {
      // Only drop the pending position this save owns; a newer drag replaces it.
      if (dragPositions.value.get(markerId) === target) {
        dragPositions.value.delete(markerId);
      }
      renderOperatorMarkers();
      syncMarkerInteractionAnchors();
    }
  };

  const finishMarkerDrag = () => {
    if (!mapInstance.value) return;
    const markerId = draggingMarkerId.value;
    const origin = draggingMarkerOrigin.value;
    const override = markerId ? dragPositions.value.get(markerId) : undefined;
    const moved = Boolean(
      markerId && origin && override && (origin.lat !== override.lat || origin.lon !== override.lon)
    );
    draggingMarkerId.value = null;
    draggingMarkerOrigin.value = null;
    // A moved marker keeps its dropped position until the server accepts or rejects
    // the move; clearing it now would redraw the old position while the save runs.
    if (markerId && !moved) {
      dragPositions.value.delete(markerId);
    }
    markerMoveArmId.value = null;
    mapInstance.value.off("mousemove", handleMarkerDrag);
    mapInstance.value.getCanvas().removeEventListener("mouseleave", finishMarkerDrag);
    mapInstance.value.dragPan.enable();
    mapInstance.value.getCanvas().style.cursor = "";
    renderOperatorMarkers();
    syncMarkerInteractionAnchors();
    if (moved && markerId && override) {
      void commitMarkerMove(markerId, override);
    }
  };

  const startMarkerDrag = (event: maplibregl.MapLayerMouseEvent) => {
    if (!mapInstance.value) return;
    const pointerEvent = event.originalEvent as MouseEvent | undefined;
    if (pointerEvent?.button !== 0) return;
    const feature = event.features?.[0];
    const markerId = feature?.properties?.id;
    if (!markerId) return;
    const marker = findMarkerById(String(markerId));
    if (!marker) return;
    if (!markerMoveArmId.value || markerMoveArmId.value !== marker.id) return;

    event.preventDefault();
    pointerEvent?.preventDefault?.();
    closeMarkerRadialMenu();
    closeMarkerCompass();
    clearHoveredOperatorMarker();
    draggingMarkerId.value = marker.id;
    draggingMarkerOrigin.value = { lat: marker.lat, lon: marker.lon };
    mapInstance.value.getCanvas().style.cursor = "grabbing";
    mapInstance.value.dragPan.disable();
    mapInstance.value.on("mousemove", handleMarkerDrag);
    mapInstance.value.once("mouseup", finishMarkerDrag);
    mapInstance.value.getCanvas().addEventListener("mouseleave", finishMarkerDrag, { once: true });
  };

  const stopMarkerDrag = () => {
    if (!mapInstance.value) return;
    mapInstance.value.off("mousemove", handleMarkerDrag);
    mapInstance.value.getCanvas().removeEventListener("mouseleave", finishMarkerDrag);
    mapInstance.value.dragPan.enable();
    mapInstance.value.getCanvas().style.cursor = "";
    draggingMarkerId.value = null;
    draggingMarkerOrigin.value = null;
    markerMoveArmId.value = null;
  };

  return {
    startMarkerDrag,
    handleMarkerDrag,
    finishMarkerDrag,
    stopMarkerDrag
  };
};
