//! Canonical polygon zone geometry calculations shared across RCH and clients.

use serde::{Deserialize, Serialize};

const EARTH_RADIUS_M: f64 = 6_371_008.8;
const EPSILON: f64 = 1e-9;

/// Geographic coordinate pair in decimal degrees.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ZoneGeoPoint {
    /// Latitude in decimal degrees.
    pub lat: f64,
    /// Longitude in decimal degrees.
    pub lon: f64,
}

/// Authoritative derived geometry metrics for a polygon zone.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ZoneGeometryMetrics {
    /// Surface area of the polygon in square meters.
    pub area_m2: f64,
    /// Centroid of the polygon in decimal degrees.
    pub centroid: ZoneGeoPoint,
}

fn points_equal(left: ZoneGeoPoint, right: ZoneGeoPoint) -> bool {
    (left.lat - right.lat).abs() <= EPSILON && (left.lon - right.lon).abs() <= EPSILON
}

fn project_point(point: ZoneGeoPoint, lat0_rad: f64, lon0_rad: f64) -> (f64, f64) {
    let lat = point.lat.to_radians();
    let lon = point.lon.to_radians();
    (
        EARTH_RADIUS_M * (lon - lon0_rad) * lat0_rad.cos(),
        EARTH_RADIUS_M * (lat - lat0_rad),
    )
}

fn projection_origin(points: &[ZoneGeoPoint]) -> (f64, f64) {
    #[allow(clippy::cast_precision_loss)]
    let count = points.len() as f64;
    let avg_lat = points.iter().map(|point| point.lat).sum::<f64>() / count;
    let avg_lon = points.iter().map(|point| point.lon).sum::<f64>() / count;
    (avg_lat.to_radians(), avg_lon.to_radians())
}

/// Filters non-finite coordinates and strips a redundant closing vertex.
#[must_use]
pub fn normalize_polygon_points(points: &[ZoneGeoPoint]) -> Vec<ZoneGeoPoint> {
    let mut normalized: Vec<ZoneGeoPoint> = points
        .iter()
        .copied()
        .filter(|point| point.lat.is_finite() && point.lon.is_finite())
        .collect();
    if normalized.len() >= 2 && points_equal(normalized[0], normalized[normalized.len() - 1]) {
        normalized.pop();
    }
    normalized
}

/// Returns a closed polygon ring suitable for planar projection or `GeoJSON` rings.
#[must_use]
pub fn close_polygon_ring(points: &[ZoneGeoPoint]) -> Vec<ZoneGeoPoint> {
    let mut ring = normalize_polygon_points(points);
    if let Some(&first) = ring.first() {
        ring.push(first);
    }
    ring
}

/// Computes the polygon surface area in square meters using local equirectangular projection.
#[must_use]
pub fn polygon_area_square_meters(points: &[ZoneGeoPoint]) -> f64 {
    let normalized = normalize_polygon_points(points);
    if normalized.len() < 3 {
        return 0.0;
    }
    let (lat0_rad, lon0_rad) = projection_origin(&normalized);
    let ring: Vec<(f64, f64)> = close_polygon_ring(&normalized)
        .into_iter()
        .map(|point| project_point(point, lat0_rad, lon0_rad))
        .collect();
    let mut twice_area = 0.0;
    for pair in ring.windows(2) {
        let (x1, y1) = pair[0];
        let (x2, y2) = pair[1];
        twice_area += x1 * y2 - x2 * y1;
    }
    twice_area.abs() / 2.0
}

/// Computes the polygon centroid in decimal degrees, or `None` if fewer than 3 finite points exist.
#[must_use]
pub fn polygon_centroid(points: &[ZoneGeoPoint]) -> Option<ZoneGeoPoint> {
    let normalized = normalize_polygon_points(points);
    if normalized.len() < 3 {
        return None;
    }
    let (lat0_rad, lon0_rad) = projection_origin(&normalized);
    let ring: Vec<(f64, f64)> = close_polygon_ring(&normalized)
        .into_iter()
        .map(|point| project_point(point, lat0_rad, lon0_rad))
        .collect();
    let mut twice_area = 0.0;
    let mut centroid_x = 0.0;
    let mut centroid_y = 0.0;
    for pair in ring.windows(2) {
        let (x1, y1) = pair[0];
        let (x2, y2) = pair[1];
        let cross = x1 * y2 - x2 * y1;
        twice_area += cross;
        centroid_x += (x1 + x2) * cross;
        centroid_y += (y1 + y2) * cross;
    }
    if twice_area.abs() <= EPSILON {
        #[allow(clippy::cast_precision_loss)]
        let count = normalized.len() as f64;
        let avg_lat = normalized.iter().map(|point| point.lat).sum::<f64>() / count;
        let avg_lon = normalized.iter().map(|point| point.lon).sum::<f64>() / count;
        return Some(ZoneGeoPoint {
            lat: avg_lat,
            lon: avg_lon,
        });
    }
    let x = centroid_x / (3.0 * twice_area);
    let y = centroid_y / (3.0 * twice_area);
    let cos_lat0 = lat0_rad.cos();
    let lat = (y / EARTH_RADIUS_M + lat0_rad).to_degrees();
    let lon = if cos_lat0.abs() <= EPSILON {
        lon0_rad.to_degrees()
    } else {
        (x / (EARTH_RADIUS_M * cos_lat0) + lon0_rad).to_degrees()
    };
    Some(ZoneGeoPoint { lat, lon })
}

/// Computes both area and centroid for a polygon zone.
#[must_use]
pub fn compute_zone_metrics(points: &[ZoneGeoPoint]) -> Option<ZoneGeometryMetrics> {
    let centroid = polygon_centroid(points)?;
    let area_m2 = polygon_area_square_meters(points);
    Some(ZoneGeometryMetrics { area_m2, centroid })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_area_and_centroid_for_square_polygon() {
        let square = [
            ZoneGeoPoint { lat: 0.0, lon: 0.0 },
            ZoneGeoPoint {
                lat: 0.0,
                lon: 0.01,
            },
            ZoneGeoPoint {
                lat: 0.01,
                lon: 0.01,
            },
            ZoneGeoPoint {
                lat: 0.01,
                lon: 0.0,
            },
        ];
        let metrics = compute_zone_metrics(&square).expect("square metrics");
        assert!((metrics.centroid.lat - 0.005).abs() < 1e-6);
        assert!((metrics.centroid.lon - 0.005).abs() < 1e-6);
        // 0.01 deg at equator is ~1111.95 m -> area ~1.2364e6 m^2
        assert!(metrics.area_m2 > 1_200_000.0 && metrics.area_m2 < 1_280_000.0);
    }

    #[test]
    fn handles_closed_rings_degenerate_polygons_and_short_inputs() {
        assert!(compute_zone_metrics(&[ZoneGeoPoint { lat: 1.0, lon: 2.0 }]).is_none());

        let closed = [
            ZoneGeoPoint {
                lat: 45.0,
                lon: -75.0,
            },
            ZoneGeoPoint {
                lat: 45.0,
                lon: -74.9,
            },
            ZoneGeoPoint {
                lat: 45.1,
                lon: -74.9,
            },
            ZoneGeoPoint {
                lat: 45.0,
                lon: -75.0,
            },
        ];
        let open = &closed[..3];
        let closed_metrics = compute_zone_metrics(&closed).expect("closed");
        let open_metrics = compute_zone_metrics(open).expect("open");
        assert!((closed_metrics.area_m2 - open_metrics.area_m2).abs() < 1e-6);
        assert!((closed_metrics.centroid.lat - open_metrics.centroid.lat).abs() < 1e-9);
        assert!((closed_metrics.centroid.lon - open_metrics.centroid.lon).abs() < 1e-9);

        let collinear = [
            ZoneGeoPoint {
                lat: 10.0,
                lon: 20.0,
            },
            ZoneGeoPoint {
                lat: 11.0,
                lon: 21.0,
            },
            ZoneGeoPoint {
                lat: 12.0,
                lon: 22.0,
            },
        ];
        let deg = compute_zone_metrics(&collinear).expect("collinear fallback");
        assert!(deg.area_m2 <= 1e-3);
        assert!((deg.centroid.lat - 11.0).abs() < 1e-6);
        assert!((deg.centroid.lon - 21.0).abs() < 1e-6);
    }
}
