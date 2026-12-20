import { describe, expect, it } from "vitest";
import { buildZoneAreaLabelFeatureCollection } from "./map-geojson";

describe("buildZoneAreaLabelFeatureCollection", () => {
  const samplePoints = [
    { lat: 0, lon: 0 },
    { lat: 0, lon: 0.01 },
    { lat: 0.01, lon: 0.01 },
    { lat: 0.01, lon: 0 }
  ];

  it("prefers server-computed areaM2 and centroid for persisted zones", () => {
    const fc = buildZoneAreaLabelFeatureCollection({
      zoneMode: false,
      draftPoints: [],
      draftPromptValue: "",
      editingZoneId: "",
      editingPoints: [],
      selectedZone: {
        id: "zone-1",
        name: "Alpha Sector",
        points: samplePoints,
        areaM2: 5_000_000,
        centroid: { lat: 12.34, lon: -56.78 }
      }
    });

    expect(fc.features).toHaveLength(1);
    expect(fc.features[0].geometry).toEqual({
      type: "Point",
      coordinates: [-56.78, 12.34]
    });
    expect(fc.features[0].properties?.label).toContain("Alpha Sector");
    expect(fc.features[0].properties?.label).toContain("5.00 km²");
  });

  it("falls back to local geometry computation for legacy servers without areaM2/centroid", () => {
    const fc = buildZoneAreaLabelFeatureCollection({
      zoneMode: false,
      draftPoints: [],
      draftPromptValue: "",
      editingZoneId: "",
      editingPoints: [],
      selectedZone: {
        id: "zone-legacy",
        name: "Legacy Sector",
        points: samplePoints
      }
    });

    expect(fc.features).toHaveLength(1);
    const coords = (fc.features[0].geometry as GeoJSON.Point).coordinates;
    expect(coords[0]).toBeCloseTo(0.005, 5);
    expect(coords[1]).toBeCloseTo(0.005, 5);
    expect(fc.features[0].properties?.label).toContain("1.24 km²");
  });
});
