import type { AddLayerObject, LayerSpecification, Map as MapLibreMap, StyleSpecification } from "maplibre-gl";

/** Colours RCH's map layers and its offline basemap are written in, and their day versions. */
const DAY_COLORS: Record<string, string> = {
  // Markers, clusters and labels
  "#00b4ff": "#24591A",
  "#e7ecf5": "#0B1A08",
  "#f3fbff": "#0B1A08",
  "#ffffff": "#0B1A08",
  "#06121e": "#FFFFFF",
  "#37f2ff": "#24591A",
  // Zones
  "#78bfff": "#123C8C",
  "#8cd0ff": "#123C8C",
  "#9fd8ff": "#123C8C",
  "#6bb3ff": "#123C8C",
  "#09314d": "#FFFFFF",
  "#042136": "#FFFFFF",
  // Sensors
  "#e7b55a": "#B45309",
  "#ffd789": "#713F12",
  "#202a30": "#FFFFFF",
  // Offline basemap (map-style.json)
  "#222128": "#F5F7F2",
  "#3e3e40": "#DDE5D6",
  "#636366": "#A9B5A4",
  "#2e2d33": "#75867C",
  "#f4f4f5": "#0B1A08"
};

const recolor = (value: unknown): unknown => {
  if (typeof value === "string") { return DAY_COLORS[value.toLowerCase()] ?? value; }
  return Array.isArray(value) ? value.map(recolor) : value;
};

/** The layer in the current mode's colours; it carries its night paint so it can go back. */
const themeLayer = <T extends AddLayerObject>(layer: T, day: boolean): T => {
  if (!("paint" in layer) || !layer.paint) { return layer; }
  const metadata = (layer.metadata ?? {}) as { nightPaint?: object };
  const nightPaint = metadata.nightPaint ?? layer.paint;
  const paint = day
    ? Object.fromEntries(Object.entries(nightPaint).map(([name, value]) => [name, recolor(value)]))
    : nightPaint;
  return { ...layer, metadata: { ...metadata, nightPaint }, paint } as T;
};

export const themeStyle = (style: StyleSpecification, day: boolean): StyleSpecification => ({
  ...style,
  layers: style.layers.map((layer) => themeLayer(layer, day))
});

/** Gives every layer added to the map from now on, by any component, the current mode's colours. */
export const themeAddedLayers = (map: MapLibreMap, isDay: () => boolean): void => {
  const addLayer = map.addLayer;
  map.addLayer = (layer, beforeId) => addLayer.call(map, themeLayer(layer, isDay()), beforeId);
};

/** The next basemap with RCH's own (GeoJSON) sources and layers kept on top, in the mode's colours. */
export const keepOverlays = (previous: StyleSpecification | undefined, next: StyleSpecification, day: boolean): StyleSpecification => {
  const sources = Object.fromEntries(
    Object.entries(previous?.sources ?? {}).filter(([, source]) => source.type === "geojson")
  );
  const overlays = (previous?.layers ?? []).filter(
    (layer: LayerSpecification) => "source" in layer && typeof layer.source === "string" && layer.source in sources
  );
  return {
    ...next,
    sources: { ...next.sources, ...sources },
    layers: [...next.layers, ...overlays.map((layer) => themeLayer(layer, day))]
  };
};
