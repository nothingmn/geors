//! The Statistics Canada National Address Register, as a point index.
//!
//! The register is a national list of placed civic addresses: house number,
//! street, city, province, postal code and a georeferenced point. OpenStreetMap
//! — the engine's own data — carries a house number at only a fraction of
//! those points, so a `/v1/reverse` at a residential door often answers with a
//! city and no street. This module makes the register answerable locally, with
//! no outbound call at query time.
//!
//! # File format
//!
//! Little-endian throughout:
//!
//! ```text
//! magic      8 bytes   b"GARNAR1\n"
//! header_len u32
//! header     JSON      {"edition": ..., "source": ..., "count": N}
//! records    N × 24    lat f64, lon f64, blob_off u32, blob_len u32
//! blob                 per record, the UTF-8 string
//!                      "housenumber\tstreet\tunit\tcity\tstate\tpostcode"
//! ```
//!
//! An empty field means the register has no value there. A tab or a newline
//! inside a field is replaced by a space when the file is built, so the fields
//! never contain the separator. `blob_off` is relative to the start of the
//! blob section.
//!
//! The file is built by the `nar-build` binary from the register's own CSVs;
//! [`expand_street_type`], [`street_line`], [`format_postcode`],
//! [`province_name`] and [`title_case`] are the field rules it applies, kept
//! here so they are unit-tested rather than buried in the importer.
//!
//! Records are sorted by `(lat, lon)`, stably: two records at the same
//! coordinate keep the order they were built in, which is what makes the
//! nearest-point tie-break in [`AddressIndex::nearest`] deterministic.
//!
//! The whole file is held in memory — the register is the largest data set the
//! sidecar touches, and an mmap of a file that is rewritten by an import would
//! need a reload dance the `ArcSwap` in the state already does better.

use std::fs;
use std::path::Path;

use geors::LonLat;
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::geo::haversine_m;

/// The distance inside which a register point is taken to be *the* address at
/// a query coordinate. Wider than a building footprint, narrower than the
/// distance at which the register stops describing the place asked about.
pub const MAX_DISTANCE_M: f64 = 50.0;

const MAGIC: &[u8; 8] = b"GARNAR1\n";
/// lat f64 + lon f64 + blob_off u32 + blob_len u32.
const RECORD_BYTES: usize = 24;
/// Metres per degree of latitude (mean), used to turn the search radius into a
/// latitude band. Longitude needs no band: the scan checks every record in it.
const M_PER_DEG_LAT: f64 = 110_574.0;

/// One register point, in the shape `/v1` reports an address in.
///
/// The field order is the member order of the JSON object, and the names and
/// types mirror [`crate::place::ApiAddress`] so a consumer can hand this object
/// over unchanged; `county` is always `null` (the register has no such field)
/// and `distance_m` is the measured distance from the query coordinate.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AddressPoint {
    pub housenumber: Option<String>,
    pub street: Option<String>,
    pub unit: Option<String>,
    pub city: Option<String>,
    pub county: Option<String>,
    pub state: Option<String>,
    pub postcode: Option<String>,
    pub country: Option<String>,
    pub country_code: String,
    pub lat: f64,
    pub lon: f64,
    pub distance_m: f64,
    pub source: String,
}

/// One record as it is built, before it is sorted and written.
#[derive(Debug, Clone)]
pub struct AddressEntry {
    pub lat: f64,
    pub lon: f64,
    pub housenumber: Option<String>,
    pub street: Option<String>,
    pub unit: Option<String>,
    pub city: Option<String>,
    pub state: Option<String>,
    pub postcode: Option<String>,
}

/// The header, as written and as read back.
#[derive(Debug, Deserialize)]
struct Header {
    edition: String,
    source: String,
    count: u32,
}

fn round(value: f64, decimals: i32) -> f64 {
    let f = 10f64.powi(decimals);
    (value * f).round() / f
}

/// A field cannot carry the separator or a record break: both become spaces.
fn clean(field: &str) -> String {
    field.replace(['\t', '\n', '\r'], " ")
}

// ---------------------------------------------------------------------------
// The register's field rules
//
// The CSVs spell a street type in the register's own abbreviations and a
// province in a two-letter code. These turn one row into the six fields the
// index stores, and they are pure so the importer cannot drift from them.
// ---------------------------------------------------------------------------

/// Expand the register's street-type abbreviation: `AVE` is `Avenue`, `RD` is
/// `Road`.
///
/// The lookup is case-insensitive and the input is trimmed first. Anything not
/// in the table comes back as it arrived (trimmed), which is what keeps the
/// register's long tail — `TRAIL`, `CLOSE`, `GREEN`, `HTS` — readable rather
/// than guessed at.
pub fn expand_street_type(raw: &str) -> String {
    let trimmed = raw.trim();
    let expanded = match trimmed.to_ascii_uppercase().as_str() {
        "AVE" => "Avenue",
        "ST" => "Street",
        "RD" => "Road",
        "DR" => "Drive",
        "LN" | "LANE" => "Lane",
        "PL" => "Place",
        "CRES" => "Crescent",
        "CRT" | "CT" => "Court",
        "WAY" => "Way",
        "HWY" => "Highway",
        "BLVD" => "Boulevard",
        "TERR" => "Terrace",
        "PKWY" => "Parkway",
        "SQ" => "Square",
        "CIR" => "Circle",
        "RTE" => "Route",
        _ => return trimmed.to_string(),
    };
    expanded.to_string()
}

/// The street line: the name, the expanded type and the direction, in that
/// order, single-spaced, with the empty parts left out.
///
/// `None` when all three are empty — a street that reads `" "` is worse than
/// no street at all.
pub fn street_line(name: &str, type_: &str, dir: &str) -> Option<String> {
    let mut parts: Vec<String> = Vec::with_capacity(3);
    let name = name.trim();
    if !name.is_empty() {
        parts.push(name.to_string());
    }
    let type_ = expand_street_type(type_);
    if !type_.is_empty() {
        parts.push(type_);
    }
    let dir = dir.trim();
    if !dir.is_empty() {
        parts.push(dir.to_string());
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join(" "))
    }
}

/// The postal code in the form a Canadian writes it: `V5T2B4` is `V5T 2B4`.
///
/// Every space is dropped before the six characters are split, so a code that
/// already carries its space is unchanged. Anything that is not six
/// alphanumeric characters — an empty cell, a code with a trailing artefact —
/// comes back trimmed and untouched, and an empty cell is `None`.
pub fn format_postcode(raw: &str) -> Option<String> {
    let compact: String = raw.chars().filter(|c| !c.is_whitespace()).collect();
    if compact.is_empty() {
        return None;
    }
    if compact.len() == 6 && compact.bytes().all(|b| b.is_ascii_alphanumeric()) {
        let (head, tail) = compact.split_at(3);
        return Some(format!("{head} {tail}"));
    }
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

/// The province's full name from the register's two-letter abbreviation.
///
/// Case-insensitive and trimmed; `None` for a blank or unknown code, so the
/// caller can fall back to the province the file itself came from.
pub fn province_name(abbr: &str) -> Option<&'static str> {
    let code = abbr.trim().to_ascii_uppercase();
    Some(match code.as_str() {
        "AB" => "Alberta",
        "BC" => "British Columbia",
        "MB" => "Manitoba",
        "NB" => "New Brunswick",
        "NL" => "Newfoundland and Labrador",
        "NS" => "Nova Scotia",
        "NT" => "Northwest Territories",
        "NU" => "Nunavut",
        "ON" => "Ontario",
        "PE" => "Prince Edward Island",
        "QC" => "Quebec",
        "SK" => "Saskatchewan",
        "YT" => "Yukon",
        _ => return None,
    })
}

/// A name that was mailed in capitals, in the shape a person writes it:
/// `MORELL` is `Morell`, `GRAHAMS ROAD` is `Grahams Road`.
///
/// The first character of every whitespace-separated word is upper-cased and
/// the rest lower-cased; the whitespace itself is left exactly as it was, so a
/// double space in the register stays a double space rather than being
/// silently tidied. It knows nothing of apostrophes or `Mc` — the register's
/// mailing municipality is already the fallback field, never the first choice.
pub fn title_case(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut at_word_start = true;
    for ch in raw.chars() {
        if ch.is_whitespace() {
            out.push(ch);
            at_word_start = true;
        } else if at_word_start {
            out.extend(ch.to_uppercase());
            at_word_start = false;
        } else {
            out.extend(ch.to_lowercase());
        }
    }
    out
}

/// Assemble the index file from `entries`.
///
/// The entries are sorted by `(lat, lon)` — stably, so equal coordinates keep
/// their input order — and written with the header, the fixed-size records and
/// the string blob.
pub fn build_index(entries: &[AddressEntry], source: &str, edition: &str) -> Vec<u8> {
    let mut sorted: Vec<&AddressEntry> = entries.iter().collect();
    sorted.sort_by(|a, b| {
        a.lat
            .total_cmp(&b.lat)
            .then_with(|| a.lon.total_cmp(&b.lon))
    });

    let mut blob: Vec<u8> = Vec::new();
    let mut records: Vec<(f64, f64, u32, u32)> = Vec::with_capacity(sorted.len());
    for entry in sorted {
        let fields = [
            entry.housenumber.as_deref().unwrap_or(""),
            entry.street.as_deref().unwrap_or(""),
            entry.unit.as_deref().unwrap_or(""),
            entry.city.as_deref().unwrap_or(""),
            entry.state.as_deref().unwrap_or(""),
            entry.postcode.as_deref().unwrap_or(""),
        ];
        let line = fields
            .iter()
            .map(|field| clean(field))
            .collect::<Vec<_>>()
            .join("\t");
        let offset = blob.len() as u32;
        blob.extend_from_slice(line.as_bytes());
        records.push((entry.lat, entry.lon, offset, line.len() as u32));
    }

    let header = json!({
        "edition": edition,
        "source": source,
        "count": records.len() as u32,
    });
    let header = serde_json::to_vec(&header).expect("a JSON object of scalars and strings");

    let mut out = Vec::with_capacity(12 + header.len() + records.len() * RECORD_BYTES + blob.len());
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&(header.len() as u32).to_le_bytes());
    out.extend_from_slice(&header);
    for (lat, lon, offset, len) in &records {
        out.extend_from_slice(&lat.to_le_bytes());
        out.extend_from_slice(&lon.to_le_bytes());
        out.extend_from_slice(&offset.to_le_bytes());
        out.extend_from_slice(&len.to_le_bytes());
    }
    out.extend_from_slice(&blob);
    out
}

/// A loaded register index: the file's bytes, and where its sections are.
pub struct AddressIndex {
    bytes: Vec<u8>,
    count: usize,
    records_start: usize,
    blob_start: usize,
    source: String,
    edition: String,
}

impl AddressIndex {
    /// Validate a whole index file held in memory.
    pub fn from_bytes(bytes: Vec<u8>) -> Result<Self, String> {
        if bytes.len() < 12 {
            return Err(format!("too short to be an index: {} bytes", bytes.len()));
        }
        if &bytes[..8] != MAGIC {
            return Err("not an address-register index: bad magic".into());
        }
        let header_len = u32::from_le_bytes(bytes[8..12].try_into().expect("4 bytes")) as usize;
        let records_start = 12usize
            .checked_add(header_len)
            .filter(|end| *end <= bytes.len())
            .ok_or_else(|| format!("header length {header_len} runs past the file"))?;
        let header: Header = serde_json::from_slice(&bytes[12..records_start])
            .map_err(|e| format!("header is not the expected JSON: {e}"))?;
        let count = header.count as usize;
        let records_end = count
            .checked_mul(RECORD_BYTES)
            .and_then(|n| records_start.checked_add(n))
            .filter(|end| *end <= bytes.len())
            .ok_or_else(|| {
                format!(
                    "the header claims {count} records, which do not fit in {} bytes",
                    bytes.len()
                )
            })?;
        let index = Self {
            bytes,
            count,
            records_start,
            blob_start: records_end,
            source: header.source,
            edition: header.edition,
        };
        index.check_records()?;
        Ok(index)
    }

    /// Read an index file from disk.
    pub fn open(path: &Path) -> Result<Self, String> {
        let bytes = fs::read(path).map_err(|e| format!("cannot read '{}': {e}", path.display()))?;
        Self::from_bytes(bytes)
    }

    /// Every blob range must lie inside the blob section.
    fn check_records(&self) -> Result<(), String> {
        for i in 0..self.count {
            let (offset, len) = (self.blob_off(i) as usize, self.blob_len(i) as usize);
            let fits = self
                .blob_start
                .checked_add(offset)
                .and_then(|at| at.checked_add(len))
                .is_some_and(|end| end <= self.bytes.len());
            if !fits {
                return Err(format!(
                    "record {i}: {len} bytes at {offset} run past the end of the file"
                ));
            }
        }
        Ok(())
    }

    /// How many register points are loaded.
    pub fn len(&self) -> usize {
        self.count
    }

    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// The attribution line the file was built with, e.g.
    /// `StatsCan NAR 2026-06`.
    pub fn source(&self) -> &str {
        &self.source
    }

    /// The register edition the file was built from, e.g. `2026-06`.
    pub fn edition(&self) -> &str {
        &self.edition
    }

    fn record_at(&self, i: usize) -> usize {
        self.records_start + i * RECORD_BYTES
    }

    fn f64_at(&self, at: usize) -> f64 {
        f64::from_le_bytes(self.bytes[at..at + 8].try_into().expect("8 bytes"))
    }

    fn u32_at(&self, at: usize) -> u32 {
        u32::from_le_bytes(self.bytes[at..at + 4].try_into().expect("4 bytes"))
    }

    fn lat_at(&self, i: usize) -> f64 {
        self.f64_at(self.record_at(i))
    }

    fn lon_at(&self, i: usize) -> f64 {
        self.f64_at(self.record_at(i) + 8)
    }

    fn blob_off(&self, i: usize) -> u32 {
        self.u32_at(self.record_at(i) + 16)
    }

    fn blob_len(&self, i: usize) -> u32 {
        self.u32_at(self.record_at(i) + 20)
    }

    /// The six address fields of record `i`; an empty field is `None`.
    fn fields_at(&self, i: usize) -> [Option<&str>; 6] {
        let at = self.blob_start + self.blob_off(i) as usize;
        let blob = &self.bytes[at..at + self.blob_len(i) as usize];
        let text = std::str::from_utf8(blob).unwrap_or("");
        let mut out: [Option<&str>; 6] = [None; 6];
        for (slot, field) in out.iter_mut().zip(text.split('\t')) {
            if !field.is_empty() {
                *slot = Some(field);
            }
        }
        out
    }

    /// The nearest register point within `max_m` metres of `(lat, lon)`.
    ///
    /// Records are sorted by latitude, so the search is a binary search to the
    /// first record at or south of `lat - dlat`, then a walk over the band
    /// `lat ± dlat` with `dlat = (max_m + 1) / 110_574` degrees; every record in
    /// the band is measured with the great-circle distance.
    ///
    /// **Tie-break.** A record replaces the best only on a *strictly* smaller
    /// distance, and the build sort is stable, so two records at exactly the
    /// same distance (the same coordinate, or a symmetric pair) resolve to the
    /// earlier one in index order. That is deterministic across reloads of the
    /// same file.
    pub fn nearest(&self, lat: f64, lon: f64, max_m: f64) -> Option<AddressPoint> {
        if self.count == 0 || !max_m.is_finite() || max_m < 0.0 {
            return None;
        }
        let dlat = (max_m + 1.0) / M_PER_DEG_LAT;
        let (low, high) = (lat - dlat, lat + dlat);

        // First record whose latitude is at or north of the band's south edge.
        let (mut lo, mut hi) = (0usize, self.count);
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            if self.lat_at(mid) < low {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }

        let query = LonLat::new(lon, lat);
        let mut best: Option<(f64, usize)> = None;
        let mut i = lo;
        while i < self.count {
            let rlat = self.lat_at(i);
            if rlat > high {
                break;
            }
            let rlon = self.lon_at(i);
            let distance = haversine_m(query, LonLat::new(rlon, rlat));
            // Strictly smaller: equal distances keep the earlier record.
            if best.is_none_or(|(best_d, _)| distance < best_d) {
                best = Some((distance, i));
            }
            i += 1;
        }

        let (distance, i) = best?;
        if distance > max_m {
            return None;
        }
        let [housenumber, street, unit, city, state, postcode] = self.fields_at(i);
        Some(AddressPoint {
            housenumber: housenumber.map(String::from),
            street: street.map(String::from),
            unit: unit.map(String::from),
            city: city.map(String::from),
            county: None,
            state: state.map(String::from),
            postcode: postcode.map(String::from),
            country: Some("Canada".into()),
            country_code: "ca".into(),
            lat: round(self.lat_at(i), 6),
            lon: round(self.lon_at(i), 6),
            distance_m: round(distance, 1),
            source: self.source.clone(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(lat: f64, lon: f64, housenumber: &str) -> AddressEntry {
        AddressEntry {
            lat,
            lon,
            housenumber: Some(housenumber.into()),
            street: Some("Dawson Street".into()),
            unit: Some("2".into()),
            city: Some("Burnaby".into()),
            state: Some("British Columbia".into()),
            postcode: Some("V5H 2A1".into()),
        }
    }

    fn bare(lat: f64, lon: f64) -> AddressEntry {
        AddressEntry {
            lat,
            lon,
            housenumber: None,
            street: None,
            unit: None,
            city: None,
            state: None,
            postcode: None,
        }
    }

    fn built(entries: &[AddressEntry]) -> AddressIndex {
        let bytes = build_index(entries, "StatsCan NAR 2026-06", "2026-06");
        AddressIndex::from_bytes(bytes).expect("a built index reads back")
    }

    /// `metres` north of `lat`, on a meridian: the mean metre per degree of
    /// latitude the great-circle distance in `geo` uses.
    fn north(lat: f64, metres: f64) -> f64 {
        lat + metres / 111_194.9
    }

    #[test]
    fn a_built_index_reads_back_with_its_header_and_its_point() {
        let entries = [entry(49.264, -122.974, "6309"), bare(49.265, -122.973)];
        let index = built(&entries);
        assert_eq!(index.len(), 2);
        assert_eq!(index.source(), "StatsCan NAR 2026-06");
        assert_eq!(index.edition(), "2026-06");

        let point = index
            .nearest(49.264, -122.974, MAX_DISTANCE_M)
            .expect("a record at the query point");
        assert_eq!(point.housenumber.as_deref(), Some("6309"));
        assert_eq!(point.street.as_deref(), Some("Dawson Street"));
        assert_eq!(point.unit.as_deref(), Some("2"));
        assert_eq!(point.city.as_deref(), Some("Burnaby"));
        assert_eq!(point.county, None, "the register has no county");
        assert_eq!(point.state.as_deref(), Some("British Columbia"));
        assert_eq!(point.postcode.as_deref(), Some("V5H 2A1"));
        assert_eq!(point.country.as_deref(), Some("Canada"));
        assert_eq!(point.country_code, "ca");
        assert_eq!(point.distance_m, 0.0);
        assert_eq!(point.source, "StatsCan NAR 2026-06");
        assert!((point.lat - 49.264).abs() < 1e-6, "{}", point.lat);
        assert!((point.lon + 122.974).abs() < 1e-6, "{}", point.lon);
    }

    #[test]
    fn the_nearest_point_twenty_two_metres_away_is_found_within_fifty() {
        let (lat, lon) = (49.264, -122.974);
        let entries = [
            entry(north(lat, 22.0), lon, "6309"),
            entry(north(lat, 120.0), lon, "6400"),
        ];
        let index = built(&entries);
        let point = index
            .nearest(lat, lon, MAX_DISTANCE_M)
            .expect("22 m is inside 50 m");
        assert_eq!(point.housenumber.as_deref(), Some("6309"));
        assert!(
            (point.distance_m - 22.0).abs() < 0.5,
            "{}",
            point.distance_m
        );
        // Rounded to one decimal, as the contract says.
        assert_eq!(point.distance_m, round(point.distance_m, 1));
        assert_eq!(point.lat, round(point.lat, 6));
    }

    #[test]
    fn nothing_beyond_the_limit_is_returned() {
        let (lat, lon) = (49.264, -122.974);
        let index = built(&[entry(north(lat, 60.0), lon, "6309")]);
        assert!(
            index.nearest(lat, lon, MAX_DISTANCE_M).is_none(),
            "60 m is outside the 50 m limit"
        );
        let point = index
            .nearest(lat, lon, 100.0)
            .expect("inside a hundred metres");
        assert!(
            (point.distance_m - 60.0).abs() < 0.5,
            "{}",
            point.distance_m
        );
    }

    #[test]
    fn the_same_distance_keeps_the_earlier_record() {
        let (lat, lon) = (49.264, -122.974);
        // Two records at one coordinate: the build sort is stable, so the
        // input order is the index order, and the scan never replaces the best
        // on an equal distance.
        let index = built(&[entry(lat, lon, "first"), entry(lat, lon, "second")]);
        assert_eq!(index.len(), 2);
        assert_eq!(
            index
                .nearest(lat, lon, MAX_DISTANCE_M)
                .unwrap()
                .housenumber
                .as_deref(),
            Some("first")
        );
        // A symmetric pair — one east, one west at the same distance — also
        // resolves to the earlier record in index order.
        let (east, west) = (lon + 0.0001, lon - 0.0001);
        let index = built(&[entry(lat, east, "east"), entry(lat, west, "west")]);
        let point = index.nearest(lat, lon, MAX_DISTANCE_M).unwrap();
        assert!(
            point.housenumber.as_deref() == Some("west"),
            "sorted by longitude, west comes first: {point:?}"
        );
    }

    #[test]
    fn an_empty_field_is_absent_and_a_tab_becomes_a_space() {
        let (lat, lon) = (49.264, -122.974);
        let mut empty = entry(lat, lon, "6309");
        empty.unit = Some(String::new());
        empty.city = Some(String::new());
        empty.street = Some("Dawson\tStreet".into());
        let index = built(&[empty, bare(lat, lon)]);
        let point = index.nearest(lat, lon, MAX_DISTANCE_M).unwrap();
        assert_eq!(point.housenumber.as_deref(), Some("6309"));
        assert_eq!(point.street.as_deref(), Some("Dawson Street"));
        assert_eq!(point.unit, None);
        assert_eq!(point.city, None);
        assert_eq!(point.state.as_deref(), Some("British Columbia"));
        // The bare record: every field absent, the point still answerable.
        let point = index.nearest(lat, lon, 50.0).unwrap();
        assert!(point.housenumber.is_some(), "the earlier of the two");
        let empty = index.fields_at(1).iter().all(|field| field.is_none());
        assert!(empty, "an all-empty record parses to six absent fields");
    }

    #[test]
    fn records_are_sorted_by_latitude_then_longitude_in_input_order() {
        let entries = [
            entry(49.30, -122.90, "c"),
            entry(49.10, -122.80, "a"),
            entry(49.20, -123.00, "b1"),
            entry(49.20, -123.00, "b2"),
            entry(49.20, -123.10, "b3"),
        ];
        let bytes = build_index(&entries, "StatsCan NAR 2026-06", "2026-06");
        let index = AddressIndex::from_bytes(bytes).unwrap();
        assert_eq!(index.len(), 5);
        let coords: Vec<(f64, f64)> = (0..index.len())
            .map(|i| (index.lat_at(i), index.lon_at(i)))
            .collect();
        let mut sorted = coords.clone();
        sorted.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.total_cmp(&b.1)));
        assert_eq!(coords, sorted);
        // Equal coordinates keep input order: b3 sorts before them on
        // longitude, then b1 and b2 stay in the order they were built.
        assert_eq!(index.fields_at(1)[0], Some("b3"));
        assert_eq!(index.fields_at(2)[0], Some("b1"));
        assert_eq!(index.fields_at(3)[0], Some("b2"));
    }

    #[test]
    fn a_file_that_is_not_an_index_is_refused() {
        let mut bytes = build_index(&[entry(49.264, -122.974, "6309")], "s", "e");
        bytes[0] = b'X';
        let message = AddressIndex::from_bytes(bytes)
            .err()
            .expect("a bad magic is refused");
        assert!(message.contains("magic"), "{message}");

        assert!(AddressIndex::from_bytes(Vec::new()).is_err());
        assert!(AddressIndex::from_bytes(b"GARNAR1\n".to_vec()).is_err());
    }

    #[test]
    fn open_reads_a_file_and_a_missing_one_is_an_error() {
        let dir = tempfile::TempDir::new().unwrap();
        let path = dir.path().join("address_points.bin");
        let bytes = build_index(&[entry(49.264, -122.974, "6309")], "s", "e");
        fs::write(&path, &bytes).unwrap();
        let index = AddressIndex::open(&path).unwrap();
        assert_eq!(index.len(), 1);
        assert!(AddressIndex::open(&dir.path().join("absent.bin")).is_err());
    }

    #[test]
    fn every_street_type_the_register_abbreviates_is_expanded() {
        let table = [
            ("AVE", "Avenue"),
            ("ST", "Street"),
            ("RD", "Road"),
            ("DR", "Drive"),
            ("LN", "Lane"),
            ("LANE", "Lane"),
            ("PL", "Place"),
            ("CRES", "Crescent"),
            ("CRT", "Court"),
            ("CT", "Court"),
            ("WAY", "Way"),
            ("HWY", "Highway"),
            ("BLVD", "Boulevard"),
            ("TERR", "Terrace"),
            ("PKWY", "Parkway"),
            ("SQ", "Square"),
            ("CIR", "Circle"),
            ("RTE", "Route"),
        ];
        for (abbr, expanded) in table {
            assert_eq!(expand_street_type(abbr), expanded, "{abbr}");
        }
        // The register writes them in capitals; a lower-case cell still reads.
        assert_eq!(expand_street_type("ave"), "Avenue");
        assert_eq!(expand_street_type("  Cres \t"), "Crescent");
    }

    #[test]
    fn a_street_type_the_table_does_not_know_comes_back_verbatim() {
        // The register's long tail: 4,199 TRAILs in British Columbia alone.
        assert_eq!(expand_street_type("TRAIL"), "TRAIL");
        assert_eq!(expand_street_type("CLOSE"), "CLOSE");
        assert_eq!(expand_street_type(" PK "), "PK");
        assert_eq!(expand_street_type(""), "");
        assert_eq!(expand_street_type("   "), "");
    }

    #[test]
    fn a_street_line_joins_the_parts_that_exist_single_spaced() {
        assert_eq!(
            street_line("Dawson", "ST", "").as_deref(),
            Some("Dawson Street")
        );
        assert_eq!(
            street_line("Haro", "ST", "W").as_deref(),
            Some("Haro Street W")
        );
        // A name with no type is the name alone, not a trailing space.
        assert_eq!(street_line("Lakeside", "", "").as_deref(), Some("Lakeside"));
        // A type with no name still reads.
        assert_eq!(street_line("", "RD", "").as_deref(), Some("Road"));
        // No name, no type, no direction: no street.
        assert_eq!(street_line("", "", ""), None);
        assert_eq!(street_line("  ", "\t", " "), None);
    }

    #[test]
    fn a_postal_code_takes_its_space_after_the_third_character() {
        assert_eq!(format_postcode("V5T2B4").as_deref(), Some("V5T 2B4"));
        // Already written the way a Canadian writes it: unchanged.
        assert_eq!(format_postcode("V5T 2B4").as_deref(), Some("V5T 2B4"));
        assert_eq!(format_postcode("A0L1G0").as_deref(), Some("A0L 1G0"));
        assert_eq!(format_postcode("").as_deref(), None);
        assert_eq!(format_postcode("   ").as_deref(), None);
        // Not six characters: trimmed and otherwise left alone.
        assert_eq!(format_postcode(" A0L1G ").as_deref(), Some("A0L1G"));
        assert_eq!(format_postcode("K1A 0A9x").as_deref(), Some("K1A 0A9x"));
    }

    #[test]
    fn every_province_abbreviation_names_its_province() {
        let table = [
            ("AB", "Alberta"),
            ("BC", "British Columbia"),
            ("MB", "Manitoba"),
            ("NB", "New Brunswick"),
            ("NL", "Newfoundland and Labrador"),
            ("NS", "Nova Scotia"),
            ("NT", "Northwest Territories"),
            ("NU", "Nunavut"),
            ("ON", "Ontario"),
            ("PE", "Prince Edward Island"),
            ("QC", "Quebec"),
            ("SK", "Saskatchewan"),
            ("YT", "Yukon"),
        ];
        for (abbr, name) in table {
            assert_eq!(province_name(abbr), Some(name), "{abbr}");
        }
        assert_eq!(province_name("bc"), Some("British Columbia"));
        assert_eq!(province_name(" On "), Some("Ontario"));
        // A blank cell and a code that is not a province: no answer.
        assert_eq!(province_name(""), None);
        assert_eq!(province_name("ZZ"), None);
        assert_eq!(province_name("CAN"), None);
    }

    #[test]
    fn a_mailed_municipality_in_capitals_is_title_cased() {
        assert_eq!(title_case("MORELL"), "Morell");
        assert_eq!(title_case("GRAHAMS ROAD"), "Grahams Road");
        assert_eq!(title_case("CORNER BROOK"), "Corner Brook");
        // Already in a readable shape: unchanged.
        assert_eq!(title_case("Saint John"), "Saint John");
        assert_eq!(title_case(""), "");
        // The register's own spacing survives; only the letters change.
        assert_eq!(
            title_case("DIVISION NO.  5, SUBD. F"),
            "Division No.  5, Subd. F"
        );
    }
}
