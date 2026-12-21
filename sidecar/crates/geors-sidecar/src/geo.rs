//! Distances and corridor sampling, in metres on a local plane.
//!
//! The engine measures distance to a place itself; this module exists for the
//! two things it cannot do: distance to an arbitrary route (the corridor) and
//! the sampling points that turn a route into a series of radius queries.

use geors::LonLat;

const EARTH_RADIUS_M: f64 = 6_371_008.8;
const DEG: f64 = std::f64::consts::PI / 180.0;
/// Metres per degree of latitude (mean); longitude scales by `cos(lat)`.
const M_PER_DEG_LAT: f64 = 110_574.0;

/// Great-circle distance, metres.
pub fn haversine_m(a: LonLat, b: LonLat) -> f64 {
    let (lat1, lat2) = (a.lat * DEG, b.lat * DEG);
    let dlat = lat2 - lat1;
    let dlon = (b.lon - a.lon) * DEG;
    let h = (dlat / 2.0).sin().powi(2) + lat1.cos() * lat2.cos() * (dlon / 2.0).sin().powi(2);
    2.0 * EARTH_RADIUS_M * h.sqrt().clamp(-1.0, 1.0).asin()
}

/// Distance from `p` to the segment `a..b`, metres.
///
/// Projected onto a plane centred on `a` — exact enough for the segment
/// lengths a corridor has (metres to a few kilometres) and much cheaper than
/// spherical geometry per candidate.
pub fn point_to_segment_m(p: LonLat, a: LonLat, b: LonLat) -> f64 {
    let kx = M_PER_DEG_LAT * (a.lat * DEG).cos();
    let ky = M_PER_DEG_LAT;
    let (px, py) = ((p.lon - a.lon) * kx, (p.lat - a.lat) * ky);
    let (bx, by) = ((b.lon - a.lon) * kx, (b.lat - a.lat) * ky);
    let len2 = bx * bx + by * by;
    if len2 <= f64::EPSILON {
        return haversine_m(p, a);
    }
    let t = ((px * bx + py * by) / len2).clamp(0.0, 1.0);
    let (dx, dy) = (px - t * bx, py - t * by);
    (dx * dx + dy * dy).sqrt()
}

/// Distance from `p` to the nearest point of a path, metres.
pub fn point_to_path_m(p: LonLat, path: &[LonLat]) -> f64 {
    match path {
        [] => f64::INFINITY,
        [only] => haversine_m(p, *only),
        _ => path
            .windows(2)
            .map(|w| point_to_segment_m(p, w[0], w[1]))
            .fold(f64::INFINITY, f64::min),
    }
}

/// Total length of a path, metres.
pub fn path_length_m(path: &[LonLat]) -> f64 {
    path.windows(2).map(|w| haversine_m(w[0], w[1])).sum()
}

fn interpolate(a: LonLat, b: LonLat, t: f64) -> LonLat {
    LonLat::new(a.lon + (b.lon - a.lon) * t, a.lat + (b.lat - a.lat) * t)
}

/// Points along `path` spaced at most `spacing_m` apart, first and last
/// included, never more than `max_samples`.
///
/// The spacing is widened when the cap would otherwise be exceeded, so a
/// 20 km route searched with a 50 m width becomes a coarser scan rather than
/// a 400-query burst — the documented trade-off in
/// `playbooks/05-api-reference.md`, §17.
pub fn sample_path(path: &[LonLat], spacing_m: f64, max_samples: usize) -> Vec<LonLat> {
    if path.len() < 2 {
        return path.to_vec();
    }
    let max_samples = max_samples.max(2);
    let total = path_length_m(path);
    let mut spacing = spacing_m.max(1.0);
    if total > 0.0 {
        let wanted = (total / spacing).ceil() as usize + 1;
        if wanted > max_samples {
            spacing = total / (max_samples - 1) as f64;
        }
    }
    let mut out = Vec::with_capacity(max_samples);
    out.push(path[0]);
    let mut walked = 0.0;
    let mut next = spacing;
    for window in path.windows(2) {
        let (a, b) = (window[0], window[1]);
        let seg = haversine_m(a, b);
        if seg <= f64::EPSILON {
            continue;
        }
        while walked + seg >= next {
            if out.len() + 1 >= max_samples {
                break;
            }
            let t = (next - walked) / seg;
            out.push(interpolate(a, b, t));
            next += spacing;
        }
        walked += seg;
    }
    let last = *path.last().expect("non-empty");
    if out.len() < max_samples {
        out.push(last);
    } else if let Some(slot) = out.last_mut() {
        *slot = last;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(lat: f64, lon: f64) -> LonLat {
        LonLat::new(lon, lat)
    }

    #[test]
    fn haversine_known_distances() {
        // Vancouver to Burnaby, about 11 km.
        let d = haversine_m(p(49.2827, -123.1207), p(49.2488, -122.9805));
        assert!((d - 10_900.0).abs() < 900.0, "{d}");
        assert_eq!(haversine_m(p(1.0, 2.0), p(1.0, 2.0)), 0.0);
        // One degree of latitude, about 111 km.
        let d = haversine_m(p(0.0, 0.0), p(1.0, 0.0));
        assert!((d - 111_195.0).abs() < 200.0, "{d}");
    }

    #[test]
    fn point_to_segment() {
        let a = p(49.0, -123.0);
        let b = p(49.0, -122.999); // ~73 m east
        // A point 100 m north of the middle of the segment.
        let north = p(49.0009, -122.9995);
        let d = point_to_segment_m(north, a, b);
        assert!((d - 100.0).abs() < 10.0, "{d}");
        // Beyond the end, the distance is to the endpoint.
        let east = p(49.0, -122.998);
        let d = point_to_segment_m(east, a, b);
        let to_end = haversine_m(east, b);
        assert!((d - to_end).abs() < 1.0, "{d} vs {to_end}");
        // A degenerate segment measures to the point.
        assert!(point_to_segment_m(north, a, a) > 0.0);
    }

    #[test]
    fn path_distance_picks_the_nearest_segment() {
        let path = [p(49.0, -123.0), p(49.0, -122.99), p(49.01, -122.99)];
        let near_first = p(49.0, -122.995);
        assert!(point_to_path_m(near_first, &path) < 5.0);
        let near_second = p(49.005, -122.9895);
        let d = point_to_path_m(near_second, &path);
        assert!(d < 60.0, "{d}");
        assert_eq!(point_to_path_m(near_first, &[]), f64::INFINITY);
        assert!(point_to_path_m(near_first, &[near_first]) == 0.0);
    }

    #[test]
    fn sampling_covers_the_path() {
        // ~1.1 km of latitude.
        let path = [p(49.0, -123.0), p(49.01, -123.0)];
        let samples = sample_path(&path, 100.0, 500);
        assert_eq!(samples[0], path[0]);
        assert_eq!(*samples.last().unwrap(), path[1]);
        // 1.1 km at 100 m spacing: 12 points, and no gap exceeds ~100 m.
        assert!((11..=14).contains(&samples.len()), "{}", samples.len());
        for w in samples.windows(2) {
            assert!(haversine_m(w[0], w[1]) <= 101.0);
        }
    }

    #[test]
    fn sampling_respects_the_cap() {
        let path = [p(49.0, -123.0), p(50.0, -123.0)]; // ~111 km
        let samples = sample_path(&path, 50.0, 20);
        assert_eq!(samples.len(), 20);
        assert_eq!(*samples.last().unwrap(), path[1]);
        // The spacing widened instead of exploding the query count.
        let gap = haversine_m(samples[0], samples[1]);
        assert!(gap > 5_000.0, "{gap}");
    }

    #[test]
    fn degenerate_paths() {
        assert_eq!(sample_path(&[], 100.0, 100).len(), 0);
        assert_eq!(sample_path(&[p(1.0, 1.0)], 100.0, 100).len(), 1);
        // A path of identical points does not loop forever.
        let same = [p(1.0, 1.0), p(1.0, 1.0)];
        assert_eq!(sample_path(&same, 10.0, 50).len(), 2);
    }
}
