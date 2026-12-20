import {
  closePolygonRing,
  formatAreaLabel,
  polygonAreaSquareMeters,
  polygonCentroid,
  polygonMidpoints,
  type GeoPoint
} from "./geometry";
import { buildMarkerSymbolKey, getMarkerSymbol } from "./markers";
import { buildTelemetryIconId, resolveTelemetryIconValue } from "./telemetry-icons";

export interface OperatorMarkerFeatureInput {
  id: string;
  name: string;
  lat: number;
  lon: number;
  symbol?: string;
  symbolSet?: string;
  category?: string;
  color?: string;
  expired?: boolean;
}

export interface ZoneFeatureInput {
  id: string;
  name: string;
  points: GeoPoint[];
  areaM2?: number;
  centroid?: GeoPoint;
}

export const toZoneCoordinates = (points: GeoPoint[]): [number, number][][] => [
  closePolygonRing(points).map((point) => [point.lon, point.lat])
];

export const buildOperatorFeatureCollection = (
  markers: OperatorMarkerFeatureInput[],
  dragPositions: ReadonlyMap<string, { lat: number; lon: number }>,
  symbolKeySet: Set<string>
): GeoJSON.FeatureCollection => ({
  type: "FeatureCollection",
  features: markers
    .filter((marker) => !marker.expired)
    .map((marker) => {
      const override = dragPositions.get(marker.id);
      const lat = override?.lat ?? marker.lat;
      const lon = override?.lon ?? marker.lon;
      const resolvedSymbol = marker.symbol ? resolveTelemetryIconValue(marker.symbol, symbolKeySet) : "";
      const resolvedCategory = marker.category ? resolveTelemetryIconValue(marker.category, symbolKeySet) : "";
      const symbolInfo =
        getMarkerSymbol(resolvedSymbol || marker.symbol || "", marker.symbolSet ?? marker.category) ??
        getMarkerSymbol(resolvedCategory || marker.category || "", marker.symbolSet ?? marker.category);
      const mdiKey = symbolInfo?.set === "mdi" ? symbolInfo.id : undefined;
      const symbolKey = mdiKey
        ? buildTelemetryIconId(mdiKey)
        : symbolInfo?.set === "napsg"
          ? buildMarkerSymbolKey(symbolInfo.set, symbolInfo.id)
          : "marker-fallback";
      return {
        type: "Feature",
        geometry: {
          type: "Point",
          coordinates: [lon, lat]
        },
        properties: {
          id: marker.id,
          name: marker.name,
          symbol: symbolKey,
          color: marker.color
        }
      };
    })
});

export const buildZoneFeatureCollection = (
  zones: ZoneFeatureInput[],
  options: {
    editingZoneId: string;
    editingPoints: GeoPoint[];
    selectedZoneId: string;
  }
): GeoJSON.FeatureCollection => {
  const features = zones
    .map((zone) => {
      const points = zone.id === options.editingZoneId ? options.editingPoints : zone.points;
      if (points.length < 3) return null;
      return {
        type: "Feature",
        geometry: {
          type: "Polygon",
          coordinates: toZoneCoordinates(points)
        },
        properties: {
          id: zone.id,
          name: zone.name,
          selected: options.selectedZoneId === zone.id ? 1 : 0
        }
      } as GeoJSON.Feature<GeoJSON.Polygon>;
    })
    .filter((feature): feature is GeoJSON.Feature<GeoJSON.Polygon> => feature !== null);

  return { type: "FeatureCollection", features };
};

export const buildDraftZoneFeatureCollection = (
  zoneMode: boolean,
  draftPoints: GeoPoint[]
): GeoJSON.FeatureCollection => {
  if (!zoneMode || draftPoints.length < 2) {
    return { type: "FeatureCollection", features: [] };
  }
  if (draftPoints.length >= 3) {
    return {
      type: "FeatureCollection",
      features: [
        {
          type: "Feature",
          geometry: {
            type: "Polygon",
            coordinates: toZoneCoordinates(draftPoints)
          },
          properties: {}
        }
      ]
    };
  }
  return {
    type: "FeatureCollection",
    features: [
      {
        type: "Feature",
        geometry: {
          type: "LineString",
          coordinates: draftPoints.map((point) => [point.lon, point.lat])
        },
        properties: {}
      }
    ]
  };
};

export const buildZoneHandleFeatureCollection = (
  editingZoneId: string,
  editingPoints: GeoPoint[],
  zoneMode: boolean,
  draftPoints: GeoPoint[]
): GeoJSON.FeatureCollection => {
  const points = editingZoneId ? editingPoints : zoneMode ? draftPoints : [];
  return {
    type: "FeatureCollection",
    features: points.map((point, index) => ({
      type: "Feature",
      geometry: {
        type: "Point",
        coordinates: [point.lon, point.lat]
      },
      properties: { index }
    }))
  };
};

export const buildZoneMidpointFeatureCollection = (
  editingZoneId: string,
  editingPoints: GeoPoint[]
): GeoJSON.FeatureCollection => {
  if (!editingZoneId || editingPoints.length < 2) {
    return { type: "FeatureCollection", features: [] };
  }
  const midpoints = polygonMidpoints(editingPoints);
  return {
    type: "FeatureCollection",
    features: midpoints.map((point, edgeIndex) => ({
      type: "Feature",
      geometry: {
        type: "Point",
        coordinates: [point.lon, point.lat]
      },
      properties: { edge_index: edgeIndex }
    }))
  };
};

export const buildZoneAreaLabelFeatureCollection = (params: {
  zoneMode: boolean;
  draftPoints: GeoPoint[];
  draftPromptValue: string;
  editingZoneId: string;
  editingPoints: GeoPoint[];
  editingZoneName?: string;
  selectedZone?: ZoneFeatureInput | null;
}): GeoJSON.FeatureCollection => {
  let points: GeoPoint[] = [];
  let labelName = "";
  let serverAreaM2: number | undefined;
  let serverCentroid: GeoPoint | undefined;
  if (params.zoneMode && params.draftPoints.length >= 3) {
    points = params.draftPoints;
    labelName = params.draftPromptValue.trim() || "Draft Zone";
  } else if (params.editingZoneId && params.editingPoints.length >= 3) {
    points = params.editingPoints;
    labelName = params.editingZoneName ?? "";
  } else if (params.selectedZone && params.selectedZone.points.length >= 3) {
    points = params.selectedZone.points;
    labelName = params.selectedZone.name;
    serverAreaM2 = params.selectedZone.areaM2;
    serverCentroid = params.selectedZone.centroid;
  }
  if (points.length < 3) {
    return { type: "FeatureCollection", features: [] };
  }
  const centroid = serverCentroid ?? polygonCentroid(points);
  if (!centroid) {
    return { type: "FeatureCollection", features: [] };
  }
  const areaM2 =
    typeof serverAreaM2 === "number" && Number.isFinite(serverAreaM2)
      ? serverAreaM2
      : polygonAreaSquareMeters(points);
  const areaLabel = formatAreaLabel(areaM2);
  const label = labelName ? `${labelName}\n${areaLabel}` : areaLabel;
  return {
    type: "FeatureCollection",
    features: [
      {
        type: "Feature",
        geometry: {
          type: "Point",
          coordinates: [centroid.lon, centroid.lat]
        },
        properties: { label }
      }
    ]
  };
};
