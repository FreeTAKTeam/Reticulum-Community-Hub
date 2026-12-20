import { describe, expect, it } from "vitest";
import {
  buildDraftZoneFeatureCollection,
  buildZoneAreaLabelFeatureCollection,
  buildZoneFeatureCollection,
  buildZoneHandleFeatureCollection,
  buildZoneMidpointFeatureCollection
} from "./map-geojson";
import { buildMarkerIconUrl, normalizeIconColor, svgToUiIconDataUrl } from "./map-marker-icons";

describe("map-geojson utilities", () => {
  const triangle = [
    { lat: 34.0, lon: -118.0 },
    { lat: 34.01, lon: -118.0 },
    { lat: 34.01, lon: -117.99 }
  ];

  it("builds polygon, draft, handle, midpoint, and area label feature collections", () => {
    const zones = buildZoneFeatureCollection([{ id: "z1", name: "Alpha", points: triangle }], {
      editingZoneId: "",
      editingPoints: [],
      selectedZoneId: "z1"
    });
    expect(zones.features).toHaveLength(1);
    expect(zones.features[0].properties).toEqual({ id: "z1", name: "Alpha", selected: 1 });

    const lineDraft = buildDraftZoneFeatureCollection(true, triangle.slice(0, 2));
    expect(lineDraft.features[0].geometry.type).toBe("LineString");

    const polyDraft = buildDraftZoneFeatureCollection(true, triangle);
    expect(polyDraft.features[0].geometry.type).toBe("Polygon");

    const handles = buildZoneHandleFeatureCollection("z1", triangle, false, []);
    expect(handles.features).toHaveLength(3);

    const midpoints = buildZoneMidpointFeatureCollection("z1", triangle);
    expect(midpoints.features).toHaveLength(3);

    const areaLabel = buildZoneAreaLabelFeatureCollection({
      zoneMode: true,
      draftPoints: triangle,
      draftPromptValue: "Sector A",
      editingZoneId: "",
      editingPoints: []
    });
    expect(areaLabel.features).toHaveLength(1);
    expect(String(areaLabel.features[0].properties?.label)).toContain("Sector A");
  });
});

describe("map-marker-icons utilities", () => {
  it("normalizes icon colors and tints svg data urls", () => {
    expect(normalizeIconColor("#ff00aa")).toBe("#ff00aa");
    expect(normalizeIconColor("invalid")).toBe("#74f7ff");
    expect(buildMarkerIconUrl("/", "napsg", "fire")).toBe("/icons/napsg/fire.svg");

    const tinted = decodeURIComponent(svgToUiIconDataUrl('<svg viewBox="0 0 24 24"></svg>', "#00ff00"));
    expect(tinted).toContain('fill="#00ff00"');
  });
});
