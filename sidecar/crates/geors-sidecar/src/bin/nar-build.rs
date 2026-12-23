//! `nar-build` — turn an extracted Statistics Canada National Address Register
//! into the point index the sidecar answers `/v1/reverse` from.
//!
//! ```text
//! nar-build <extracted_dir> <out_file> [--edition 2026-06]
//! ```
//!
//! The register is a ZIP of CSV pairs per province: `Address_<code>.csv` (or
//! `Address_<code>_part_<n>.csv` where a province is split) holds the civic
//! addresses, and `Location_<code>.csv` holds one georeferenced point per
//! `LOC_GUID`. The two are joined on that key.
//!
//! The point for a location is the building point (`BG_LATITUDE`,
//! `BG_LONGITUDE`) where the register has one, and the blockface representative
//! point (`BF_REPPOINT_LATITUDE`, `BF_REPPOINT_LONGITUDE`) where it does not.
//! An address whose location has neither — the register ships about seven
//! thousand of those in Newfoundland alone — has no place on a map and is
//! dropped, and so is a location whose key no address names.
//!
//! Provinces are imported one at a time, in the register's own code order, so
//! only one province's location table is in memory beside the entries already
//! built. The output is written by [`build_index`], which sorts it and holds
//! the whole file in memory; at the June 2026 edition that is about 17.4
//! million address rows.

use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap};
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, Instant};

use geors_sidecar::nar::{
    AddressEntry, AddressIndex, build_index, format_postcode, province_name, street_line,
    title_case,
};

/// The edition this importer assumes when `--edition` is not given.
const DEFAULT_EDITION: &str = "2026-06";

/// The address columns one row is turned into an [`AddressEntry`] from. A file
/// missing any of them is refused rather than silently emptied.
const ADDRESS_COLUMNS: [&str; 11] = [
    "LOC_GUID",
    "APT_NO_LABEL",
    "CIVIC_NO",
    "CIVIC_NO_SUFFIX",
    "OFFICIAL_STREET_NAME",
    "OFFICIAL_STREET_TYPE",
    "OFFICIAL_STREET_DIR",
    "CSD_ENG_NAME",
    "MAIL_MUN_NAME",
    "MAIL_PROV_ABVN",
    "MAIL_POSTAL_CODE",
];

/// The location columns a point is read from.
const LOCATION_COLUMNS: [&str; 5] = [
    "LOC_GUID",
    "BG_LATITUDE",
    "BG_LONGITUDE",
    "BF_REPPOINT_LATITUDE",
    "BF_REPPOINT_LONGITUDE",
];

/// The register's province codes, in code order, against the abbreviation the
/// address rows carry. The code is the fallback when a row's own province cell
/// is blank — the register leaves it blank on about seven thousand
/// Newfoundland rows.
const PROVINCES: [(&str, &str); 13] = [
    ("10", "NL"),
    ("11", "PE"),
    ("12", "NS"),
    ("13", "NB"),
    ("24", "QC"),
    ("35", "ON"),
    ("46", "MB"),
    ("47", "SK"),
    ("48", "AB"),
    ("59", "BC"),
    ("60", "YT"),
    ("61", "NT"),
    ("62", "NU"),
];

fn usage() -> &'static str {
    "usage: nar-build <extracted_dir> <out_file> [--edition 2026-06]

  <extracted_dir>  the unpacked register: an Addresses/ directory of
                   Address_<code>.csv or Address_<code>_part_<n>.csv files, and
                   a Locations/ directory of Location_<code>... files.
  <out_file>       the index to write, e.g. /data/address_points.bin
  --edition <e>    the register release, which becomes the attribution line
                   `StatsCan NAR <e>` on every point. Defaults to 2026-06."
}

// ---------------------------------------------------------------------------
// Arguments
// ---------------------------------------------------------------------------

#[derive(Debug)]
struct Args {
    extracted: PathBuf,
    out: PathBuf,
    edition: String,
    edition_was_given: bool,
}

fn parse_args<I: Iterator<Item = String>>(mut args: I) -> Result<Args, String> {
    let mut positional: Vec<String> = Vec::new();
    let mut edition: Option<String> = None;
    while let Some(arg) = args.next() {
        if arg == "--help" || arg == "-h" {
            return Err(usage().to_string());
        }
        if let Some(value) = arg.strip_prefix("--edition=") {
            edition = Some(value.to_string());
        } else if arg == "--edition" {
            let value = args.next().ok_or("--edition needs a value")?;
            edition = Some(value);
        } else if arg.starts_with("--") {
            return Err(format!("unknown option '{arg}'\n\n{}", usage()));
        } else {
            positional.push(arg);
        }
    }
    let mut positional = positional.into_iter();
    let extracted = positional.next().ok_or_else(|| usage().to_string())?;
    let out = positional.next().ok_or_else(|| usage().to_string())?;
    if let Some(extra) = positional.next() {
        return Err(format!("unexpected argument '{extra}'\n\n{}", usage()));
    }
    Ok(Args {
        extracted: PathBuf::from(extracted),
        out: PathBuf::from(out),
        edition_was_given: edition.is_some(),
        edition: edition.unwrap_or_else(|| DEFAULT_EDITION.to_string()),
    })
}

// ---------------------------------------------------------------------------
// The register's files
// ---------------------------------------------------------------------------

/// `Address_59_part_2` is `("Address", "59")`; `Location_10` is `("Location",
/// "10")`. Anything else in the directory is not ours to read.
fn file_kind_and_code(path: &Path) -> Option<(&'static str, String)> {
    let stem = path.file_stem()?.to_str()?;
    let mut parts = stem.split('_');
    let kind = match parts.next()? {
        "Address" => "Address",
        "Location" => "Location",
        _ => return None,
    };
    let code = parts.next()?;
    if code.is_empty() || !code.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    // `Address_59_part_2` carries a part number; `Address_59` carries nothing.
    match parts.next() {
        None => Some((kind, code.to_string())),
        Some("part") => {
            let part = parts.next()?;
            if part.is_empty()
                || !part.bytes().all(|b| b.is_ascii_digit())
                || parts.next().is_some()
            {
                return None;
            }
            Some((kind, code.to_string()))
        }
        Some(_) => None,
    }
}

/// The province a register code stands for, as the name the API reports.
fn province_from_code(code: &str) -> Option<&'static str> {
    let abbr = PROVINCES.iter().find(|(c, _)| *c == code)?.1;
    province_name(abbr)
}

#[derive(Default)]
struct ProvinceFiles {
    addresses: Vec<PathBuf>,
    locations: Vec<PathBuf>,
}

/// Group `<extracted_dir>/Addresses` and `<extracted_dir>/Locations` by province
/// code, in code order and with the part files in name order.
fn collect_files(extracted: &Path) -> Result<BTreeMap<String, ProvinceFiles>, String> {
    let mut by_code: BTreeMap<String, ProvinceFiles> = BTreeMap::new();
    for (dir, wanted) in [("Addresses", "Address"), ("Locations", "Location")] {
        let path = extracted.join(dir);
        let listing =
            fs::read_dir(&path).map_err(|e| format!("cannot list '{}': {e}", path.display()))?;
        for entry in listing {
            let entry = entry.map_err(|e| format!("cannot list '{}': {e}", path.display()))?;
            let file = entry.path();
            if file
                .extension()
                .is_none_or(|ext| !ext.eq_ignore_ascii_case("csv"))
            {
                continue;
            }
            let Some((kind, code)) = file_kind_and_code(&file) else {
                continue;
            };
            // The directory says which half of the pair this file is; a file
            // that names the other half is not what the directory promised.
            if kind != wanted {
                continue;
            }
            let slot = by_code.entry(code).or_default();
            if kind == "Address" {
                slot.addresses.push(file);
            } else {
                slot.locations.push(file);
            }
        }
    }
    for files in by_code.values_mut() {
        files.addresses.sort();
        files.locations.sort();
    }
    Ok(by_code)
}

// ---------------------------------------------------------------------------
// CSV
// ---------------------------------------------------------------------------

/// Read one CSV record into `raw`, in the RFC 4180 shape the register ships:
/// fields separated by commas, a field that contains one of them wrapped in
/// `"`, a quote inside such a field doubled. A record whose quoted field holds
/// a line break spans more than one line, so the read continues until the
/// quotes balance.
fn read_record<R: BufRead>(reader: &mut R, raw: &mut Vec<u8>) -> io::Result<bool> {
    raw.clear();
    if reader.read_until(b'\n', raw)? == 0 {
        return Ok(false);
    }
    while raw.iter().filter(|b| **b == b'"').count() % 2 == 1 {
        if reader.read_until(b'\n', raw)? == 0 {
            break;
        }
    }
    Ok(true)
}

/// Split one record into its fields, borrowed unless a field needed unescaping.
fn parse_record(text: &str) -> Vec<Cow<'_, str>> {
    let text = text.strip_suffix('\n').unwrap_or(text);
    let text = text.strip_suffix('\r').unwrap_or(text);
    let mut fields = Vec::with_capacity(32);
    let mut at = 0usize;
    loop {
        let (field, next) = field_at(text, at);
        fields.push(field);
        if next > text.len() {
            // An unterminated quote took the rest of the record.
            break;
        }
        if text.as_bytes().get(next) == Some(&b',') {
            at = next + 1;
            continue;
        }
        break;
    }
    fields
}

/// The field starting at `at`, and the index just past it.
fn field_at(text: &str, at: usize) -> (Cow<'_, str>, usize) {
    let bytes = text.as_bytes();
    if bytes.get(at) != Some(&b'"') {
        let end = bytes[at..]
            .iter()
            .position(|b| *b == b',')
            .map_or(bytes.len(), |offset| at + offset);
        return (Cow::Borrowed(&text[at..end]), end);
    }
    // Quoted: walk to the closing quote, a doubled quote being one quote.
    let mut pieces: Vec<&str> = Vec::new();
    let mut cursor = at + 1;
    loop {
        match bytes[cursor..].iter().position(|b| *b == b'"') {
            None => {
                pieces.push(&text[cursor..]);
                return (Cow::Owned(pieces.join("\"")), bytes.len() + 1);
            }
            Some(offset) => {
                let quote = cursor + offset;
                pieces.push(&text[cursor..quote]);
                if bytes.get(quote + 1) == Some(&b'"') {
                    cursor = quote + 2;
                } else if pieces.len() == 1 {
                    return (Cow::Borrowed(pieces[0]), quote + 1);
                } else {
                    return (Cow::Owned(pieces.join("\"")), quote + 1);
                }
            }
        }
    }
}

/// Where each wanted column sits in this file's header, refusing a file that
/// does not have all of them. A byte-order mark on the first cell is dropped.
fn column_index(
    fields: &[Cow<'_, str>],
    wanted: &[&str],
    path: &Path,
) -> Result<HashMap<String, usize>, String> {
    let mut index = HashMap::with_capacity(fields.len());
    for (position, name) in fields.iter().enumerate() {
        let name = name.trim_start_matches('\u{feff}').trim();
        index.entry(name.to_string()).or_insert(position);
    }
    let missing: Vec<&str> = wanted
        .iter()
        .copied()
        .filter(|name| !index.contains_key(*name))
        .collect();
    if !missing.is_empty() {
        return Err(format!(
            "'{}' is missing the column {}; its header is {}",
            path.display(),
            missing.join(", "),
            fields
                .iter()
                .map(|field| field.trim_start_matches('\u{feff}').trim())
                .collect::<Vec<_>>()
                .join(",")
        ));
    }
    Ok(index)
}

/// One cell by column name; a row too short for it reads as empty.
fn cell<'a>(fields: &'a [Cow<'a, str>], columns: &HashMap<String, usize>, name: &str) -> &'a str {
    let Some(position) = columns.get(name) else {
        return "";
    };
    fields.get(*position).map_or("", |field| field.as_ref())
}

fn non_empty(text: String) -> Option<String> {
    if text.is_empty() { None } else { Some(text) }
}

// ---------------------------------------------------------------------------
// Field rules the importer applies to a row
// ---------------------------------------------------------------------------

fn parse_coordinate(raw: &str) -> Option<f64> {
    let text = raw.trim();
    if text.is_empty() {
        return None;
    }
    text.parse::<f64>().ok().filter(|value| value.is_finite())
}

fn in_range(lat: f64, lon: f64) -> bool {
    (-90.0..=90.0).contains(&lat) && (-180.0..=180.0).contains(&lon)
}

/// The building point where the register has both its coordinates, the
/// blockface representative point where it does not, and nothing where it has
/// neither.
fn location_point(bg_lat: &str, bg_lon: &str, bf_lat: &str, bf_lon: &str) -> Option<(f64, f64)> {
    if let (Some(lat), Some(lon)) = (parse_coordinate(bg_lat), parse_coordinate(bg_lon)) {
        return Some((lat, lon));
    }
    match (parse_coordinate(bf_lat), parse_coordinate(bf_lon)) {
        (Some(lat), Some(lon)) => Some((lat, lon)),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// The import
// ---------------------------------------------------------------------------

#[derive(Debug, Default, Clone, Copy)]
struct Drops {
    /// The address names a location the province's location files do not hold.
    no_location: u64,
    /// The location exists but carries neither point.
    no_point: u64,
    /// The point is not a coordinate on Earth.
    invalid_point: u64,
    /// The row has fewer cells than its header.
    malformed: u64,
}

#[derive(Debug)]
struct ProvinceReport {
    code: String,
    province: &'static str,
    address_files: usize,
    location_files: usize,
    location_rows: u64,
    locations_without_point: u64,
    rows: u64,
    entries: u64,
    elapsed: Duration,
}

#[derive(Debug)]
struct Report {
    provinces: Vec<ProvinceReport>,
    rows: u64,
    entries: u64,
    drops: Drops,
    bytes: usize,
    parse_elapsed: Duration,
    write_elapsed: Duration,
    edition: String,
    source: String,
    out: PathBuf,
}

fn read_error(path: &Path, error: &io::Error) -> String {
    format!("cannot read '{}': {error}", path.display())
}

fn open_reader(path: &Path) -> Result<BufReader<File>, String> {
    let file = File::open(path).map_err(|e| format!("cannot open '{}': {e}", path.display()))?;
    Ok(BufReader::with_capacity(1 << 20, file))
}

/// Load a province's location files into `LOC_GUID → point`, a location with
/// no point kept as `None` so the report can tell that apart from a missing key.
fn load_locations(
    files: &[PathBuf],
    points: &mut HashMap<String, Option<(f64, f64)>>,
) -> Result<(u64, u64), String> {
    let mut rows = 0u64;
    let mut without_point = 0u64;
    for path in files {
        let mut reader = open_reader(path)?;
        let mut raw: Vec<u8> = Vec::with_capacity(4096);
        let mut columns: Option<HashMap<String, usize>> = None;
        let mut header_len = 0usize;
        while read_record(&mut reader, &mut raw).map_err(|e| read_error(path, &e))? {
            let text = String::from_utf8_lossy(&raw);
            let fields = parse_record(&text);
            if columns.is_none() {
                header_len = fields.len();
                columns = Some(column_index(&fields, &LOCATION_COLUMNS, path)?);
                continue;
            }
            if fields.len() < header_len {
                continue;
            }
            let columns = columns.as_ref().expect("set on the first record");
            let guid = cell(&fields, columns, "LOC_GUID").trim();
            if guid.is_empty() {
                continue;
            }
            let point = location_point(
                cell(&fields, columns, "BG_LATITUDE"),
                cell(&fields, columns, "BG_LONGITUDE"),
                cell(&fields, columns, "BF_REPPOINT_LATITUDE"),
                cell(&fields, columns, "BF_REPPOINT_LONGITUDE"),
            );
            if point.is_none() {
                without_point += 1;
            }
            points.insert(guid.to_string(), point);
            rows += 1;
        }
    }
    Ok((rows, without_point))
}

/// Stream a province's address files into `entries`.
fn read_addresses(
    files: &[PathBuf],
    points: &HashMap<String, Option<(f64, f64)>>,
    fallback_province: &'static str,
    entries: &mut Vec<AddressEntry>,
    drops: &mut Drops,
) -> Result<u64, String> {
    let mut rows = 0u64;
    for path in files {
        let mut reader = open_reader(path)?;
        let mut raw: Vec<u8> = Vec::with_capacity(4096);
        let mut columns: Option<HashMap<String, usize>> = None;
        let mut header_len = 0usize;
        while read_record(&mut reader, &mut raw).map_err(|e| read_error(path, &e))? {
            let text = String::from_utf8_lossy(&raw);
            let fields = parse_record(&text);
            if columns.is_none() {
                header_len = fields.len();
                columns = Some(column_index(&fields, &ADDRESS_COLUMNS, path)?);
                continue;
            }
            if fields.len() < header_len {
                drops.malformed += 1;
                continue;
            }
            rows += 1;
            let columns = columns.as_ref().expect("set on the first record");

            let Some(point) = points.get(cell(&fields, columns, "LOC_GUID").trim()) else {
                drops.no_location += 1;
                continue;
            };
            let Some((lat, lon)) = *point else {
                drops.no_point += 1;
                continue;
            };
            if !in_range(lat, lon) {
                drops.invalid_point += 1;
                continue;
            }

            let mut housenumber = String::new();
            housenumber.push_str(cell(&fields, columns, "CIVIC_NO").trim());
            housenumber.push_str(cell(&fields, columns, "CIVIC_NO_SUFFIX").trim());

            let street = street_line(
                cell(&fields, columns, "OFFICIAL_STREET_NAME"),
                cell(&fields, columns, "OFFICIAL_STREET_TYPE"),
                cell(&fields, columns, "OFFICIAL_STREET_DIR"),
            );

            // The census subdivision is the municipality the address actually
            // sits in; where the register has none (unincorporated ground), the
            // mailing municipality stands in, in the reader's case.
            let subdivision = cell(&fields, columns, "CSD_ENG_NAME").trim();
            let city = if subdivision.is_empty() {
                non_empty(title_case(cell(&fields, columns, "MAIL_MUN_NAME")))
            } else {
                Some(subdivision.to_string())
            };

            let state = province_name(cell(&fields, columns, "MAIL_PROV_ABVN"))
                .unwrap_or(fallback_province);

            entries.push(AddressEntry {
                lat,
                lon,
                housenumber: non_empty(housenumber),
                street,
                unit: non_empty(cell(&fields, columns, "APT_NO_LABEL").trim().to_string()),
                city,
                state: Some(state.to_string()),
                postcode: format_postcode(cell(&fields, columns, "MAIL_POSTAL_CODE")),
            });
        }
    }
    Ok(rows)
}

fn run(args: &Args) -> Result<Report, String> {
    if !args.edition_was_given {
        println!(
            "nar-build: no --edition given; attributing every point to StatsCan NAR {DEFAULT_EDITION}"
        );
    }
    let source = format!("StatsCan NAR {}", args.edition);
    println!("nar-build: {source} from '{}'", args.extracted.display());

    let by_code = collect_files(&args.extracted)?;
    let address_files: usize = by_code.values().map(|files| files.addresses.len()).sum();
    let location_files: usize = by_code.values().map(|files| files.locations.len()).sum();
    println!(
        "nar-build: {address_files} address files, {location_files} location files, {} provinces",
        by_code.len()
    );
    if address_files == 0 {
        return Err(format!(
            "'{}' holds no Address_<code>.csv files",
            args.extracted.join("Addresses").display()
        ));
    }

    let started = Instant::now();
    let mut drops = Drops::default();
    let mut entries: Vec<AddressEntry> = Vec::new();
    let mut provinces: Vec<ProvinceReport> = Vec::new();
    for (code, files) in &by_code {
        let Some(province) = province_from_code(code) else {
            return Err(format!("no province is register code '{code}'"));
        };
        let province_started = Instant::now();
        // Only this province's location table is in memory beside the entries.
        let hint = files
            .locations
            .iter()
            .filter_map(|path| fs::metadata(path).ok())
            .map(|meta| meta.len())
            .sum::<u64>()
            / 220;
        let mut points: HashMap<String, Option<(f64, f64)>> = HashMap::with_capacity(hint as usize);
        let (location_rows, locations_without_point) =
            load_locations(&files.locations, &mut points)?;
        let before = entries.len();
        let rows = read_addresses(
            &files.addresses,
            &points,
            province,
            &mut entries,
            &mut drops,
        )?;
        let report = ProvinceReport {
            code: code.clone(),
            province,
            address_files: files.addresses.len(),
            location_files: files.locations.len(),
            location_rows,
            locations_without_point,
            rows,
            entries: (entries.len() - before) as u64,
            elapsed: province_started.elapsed(),
        };
        println!(
            "{:>2} {:<27} {:>10} rows {:>10} points  {:>8.1} s",
            report.code,
            report.province,
            report.rows,
            report.entries,
            report.elapsed.as_secs_f64()
        );
        provinces.push(report);
    }
    let parse_elapsed = started.elapsed();

    let write_started = Instant::now();
    let bytes = build_index(&entries, &source, &args.edition);
    if let Some(parent) = args
        .out
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        fs::create_dir_all(parent)
            .map_err(|e| format!("cannot create '{}': {e}", parent.display()))?;
    }
    fs::write(&args.out, &bytes)
        .map_err(|e| format!("cannot write '{}': {e}", args.out.display()))?;
    let write_elapsed = write_started.elapsed();

    Ok(Report {
        rows: provinces.iter().map(|report| report.rows).sum(),
        entries: entries.len() as u64,
        provinces,
        drops,
        bytes: bytes.len(),
        parse_elapsed,
        write_elapsed,
        edition: args.edition.clone(),
        source,
        out: args.out.clone(),
    })
}

fn print_report(report: &Report) -> Result<(), String> {
    let address_files: usize = report.provinces.iter().map(|p| p.address_files).sum();
    let location_files: usize = report.provinces.iter().map(|p| p.location_files).sum();
    let location_rows: u64 = report.provinces.iter().map(|p| p.location_rows).sum();
    let without_point: u64 = report
        .provinces
        .iter()
        .map(|p| p.locations_without_point)
        .sum();

    println!();
    println!(
        "sources       {address_files} address files and {location_files} location files, {} provinces",
        report.provinces.len()
    );
    println!("locations     {location_rows} rows, {without_point} with no point");
    println!("total rows    {}", report.rows);
    println!("total points  {}", report.entries);
    println!(
        "dropped       {} no location, {} no point, {} out-of-range point, {} malformed row",
        report.drops.no_location,
        report.drops.no_point,
        report.drops.invalid_point,
        report.drops.malformed
    );
    println!(
        "elapsed       {:.1} s parse, {:.1} s build and write, {:.1} s total",
        report.parse_elapsed.as_secs_f64(),
        report.write_elapsed.as_secs_f64(),
        report.parse_elapsed.as_secs_f64() + report.write_elapsed.as_secs_f64()
    );
    println!(
        "wrote         '{}' — {} bytes",
        report.out.display(),
        report.bytes
    );

    // Read the file back the way the sidecar will, so a bad write is caught
    // here rather than at the first query.
    let index = AddressIndex::open(&report.out)?;
    println!(
        "verified      {} records, edition {}, source {}, {} bytes on disk",
        index.len(),
        index.edition(),
        index.source(),
        fs::metadata(&report.out)
            .map(|meta| meta.len())
            .unwrap_or(0)
    );
    if index.len() as u64 != report.entries {
        return Err(format!(
            "the file reads back {} records but {} were built",
            index.len(),
            report.entries
        ));
    }
    if index.edition() != report.edition || index.source() != report.source {
        return Err(format!(
            "the file's header reads '{}' / '{}'",
            index.source(),
            index.edition()
        ));
    }
    Ok(())
}

fn main() -> ExitCode {
    let args = match parse_args(std::env::args().skip(1)) {
        Ok(args) => args,
        Err(message) => {
            eprintln!("{message}");
            return ExitCode::from(2);
        }
    };
    match run(&args).and_then(|report| print_report(&report).map(|()| report)) {
        Ok(_) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("nar-build: {message}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_record_splits_on_commas_with_its_quoted_cells_whole() {
        let fields = parse_record("a,b,c\n");
        let fields: Vec<&str> = fields.iter().map(|f| f.as_ref()).collect();
        assert_eq!(fields, vec!["a", "b", "c"]);

        // A quoted cell holds the comma the register uses in a subdivision name.
        let fields = parse_record("10,\"Division No.  5, Subd. F\",SNO\r\n");
        let fields: Vec<&str> = fields.iter().map(|f| f.as_ref()).collect();
        assert_eq!(fields, vec!["10", "Division No.  5, Subd. F", "SNO"]);

        // Empty cells, including the trailing one, are fields.
        let fields = parse_record(",,x,,\n");
        let fields: Vec<&str> = fields.iter().map(|f| f.as_ref()).collect();
        assert_eq!(fields, vec!["", "", "x", "", ""]);
    }

    #[test]
    fn a_doubled_quote_inside_a_quoted_cell_is_one_quote() {
        let fields = parse_record("\"a\"\"b\",c\n");
        let fields: Vec<&str> = fields.iter().map(|f| f.as_ref()).collect();
        assert_eq!(fields, vec!["a\"b", "c"]);

        let fields = parse_record("\"\"\"\",x\n");
        let fields: Vec<&str> = fields.iter().map(|f| f.as_ref()).collect();
        assert_eq!(fields, vec!["\"", "x"]);
    }

    #[test]
    fn a_quoted_cell_may_hold_a_line_break() {
        let csv = b"a,\"two\nlines\",c\nnext,row,here\n";
        let mut reader = BufReader::new(&csv[..]);
        let mut raw: Vec<u8> = Vec::new();

        assert!(read_record(&mut reader, &mut raw).unwrap());
        let text = String::from_utf8_lossy(&raw);
        let record = parse_record(&text);
        let fields: Vec<&str> = record.iter().map(|f| f.as_ref()).collect();
        assert_eq!(fields, vec!["a", "two\nlines", "c"]);

        assert!(read_record(&mut reader, &mut raw).unwrap());
        assert_eq!(String::from_utf8_lossy(&raw), "next,row,here\n");
        assert!(!read_record(&mut reader, &mut raw).unwrap(), "end of input");
    }

    #[test]
    fn the_register_file_names_are_read_and_everything_else_ignored() {
        assert_eq!(
            file_kind_and_code(Path::new("/x/Address_59.csv")),
            Some(("Address", "59".to_string()))
        );
        assert_eq!(
            file_kind_and_code(Path::new("/x/Address_24_part_6.csv")),
            Some(("Address", "24".to_string()))
        );
        assert_eq!(
            file_kind_and_code(Path::new("/x/Location_10.csv")),
            Some(("Location", "10".to_string()))
        );
        assert_eq!(file_kind_and_code(Path::new("/x/NARguide.pdf")), None);
        assert_eq!(file_kind_and_code(Path::new("/x/Address_BC.csv")), None);
        assert_eq!(
            file_kind_and_code(Path::new("/x/Address_59_part.csv")),
            None
        );
        assert_eq!(
            file_kind_and_code(Path::new("/x/Address_59_part_1_1.csv")),
            None
        );
    }

    #[test]
    fn every_register_code_names_a_province() {
        for (code, abbr) in PROVINCES {
            assert_eq!(
                province_from_code(code),
                province_name(abbr),
                "{code} should be {abbr}"
            );
        }
        assert_eq!(province_from_code("59"), Some("British Columbia"));
        assert_eq!(province_from_code("99"), None);
    }

    #[test]
    fn a_location_takes_its_building_point_then_its_blockface_point() {
        assert_eq!(
            location_point("49.1", "-122.9", "49.2", "-122.8"),
            Some((49.1, -122.9))
        );
        // No building point: the blockface representative point stands in.
        assert_eq!(
            location_point("", "", "49.2", "-122.8"),
            Some((49.2, -122.8))
        );
        // Neither: nowhere to put the address.
        assert_eq!(location_point("", "", "", ""), None);
        assert_eq!(location_point("north", "west", "", ""), None);
        assert_eq!(location_point("nan", "-122.9", "", ""), None);
    }

    #[test]
    fn a_row_is_turned_into_the_address_it_describes() {
        let header = "LOC_GUID,ADDR_GUID,APT_NO_LABEL,CIVIC_NO,CIVIC_NO_SUFFIX,OFFICIAL_STREET_NAME,\
                      OFFICIAL_STREET_TYPE,OFFICIAL_STREET_DIR,PROV_CODE,CSD_ENG_NAME,CSD_FRE_NAME,\
                      CSD_TYPE_ENG_CODE,CSD_TYPE_FRE_CODE,MAIL_STREET_NAME,MAIL_STREET_TYPE,MAIL_STREET_DIR,\
                      MAIL_MUN_NAME,MAIL_PROV_ABVN,MAIL_POSTAL_CODE";
        let fields = parse_record(header);
        let columns = column_index(&fields, &ADDRESS_COLUMNS, Path::new("Address_59.csv")).unwrap();

        let row = parse_record(
            "g1,a1,,6309,,Dawson,ST,,59,Burnaby,Burnaby,CY,CY,Dawson,ST,,BURNABY,BC,V5H2A1\n",
        );
        let subdivisions = cell(&row, &columns, "CSD_ENG_NAME").trim();
        assert_eq!(subdivisions, "Burnaby");
        assert_eq!(
            street_line(
                cell(&row, &columns, "OFFICIAL_STREET_NAME"),
                cell(&row, &columns, "OFFICIAL_STREET_TYPE"),
                cell(&row, &columns, "OFFICIAL_STREET_DIR"),
            )
            .as_deref(),
            Some("Dawson Street")
        );
        assert_eq!(
            format_postcode(cell(&row, &columns, "MAIL_POSTAL_CODE")).as_deref(),
            Some("V5H 2A1")
        );

        // A blank province cell falls back to the province the file came from;
        // a blank subdivision falls back to the mailing municipality.
        let row = parse_record("g1,a1,2,10A,,River,RD,,10,,,SNO,SNO,RIVER,RD,,GALLANTS,,A0L1G0\n");
        assert_eq!(province_name(cell(&row, &columns, "MAIL_PROV_ABVN")), None);
        assert_eq!(province_from_code("10"), Some("Newfoundland and Labrador"));
        assert_eq!(
            title_case(cell(&row, &columns, "MAIL_MUN_NAME")),
            "Gallants"
        );
        assert_eq!(
            format_postcode(cell(&row, &columns, "MAIL_POSTAL_CODE")).as_deref(),
            Some("A0L 1G0")
        );
    }

    #[test]
    fn a_missing_column_refuses_the_file_and_names_it() {
        let fields = parse_record("LOC_GUID,APT_NO_LABEL,CIVIC_NO\n");
        let message = column_index(&fields, &ADDRESS_COLUMNS, Path::new("Address_59.csv"))
            .expect_err("a file without the columns is refused");
        assert!(
            message.contains("missing the column CIVIC_NO_SUFFIX,"),
            "{message}"
        );
        assert!(message.contains("Address_59.csv"), "{message}");
        assert!(
            message.contains("its header is LOC_GUID,APT_NO_LABEL,CIVIC_NO"),
            "{message}"
        );
    }

    #[test]
    fn the_arguments_are_the_directory_the_output_and_an_optional_edition() {
        let args = parse_args(
            ["extracted", "out/address_points.bin"]
                .map(String::from)
                .into_iter(),
        )
        .unwrap();
        assert_eq!(args.extracted, PathBuf::from("extracted"));
        assert_eq!(args.out, PathBuf::from("out/address_points.bin"));
        assert_eq!(args.edition, DEFAULT_EDITION);
        assert!(!args.edition_was_given);

        let args = parse_args(
            ["extracted", "out.bin", "--edition", "2025-12"]
                .map(String::from)
                .into_iter(),
        )
        .unwrap();
        assert_eq!(args.edition, "2025-12");
        assert!(args.edition_was_given);

        let args = parse_args(
            ["--edition=2025-12", "extracted", "out.bin"]
                .map(String::from)
                .into_iter(),
        )
        .unwrap();
        assert_eq!(args.edition, "2025-12");

        assert!(parse_args(["only-one"].map(String::from).into_iter()).is_err());
        assert!(
            parse_args(["a", "b", "--nope"].map(String::from).into_iter())
                .unwrap_err()
                .contains("unknown option")
        );
    }

    #[test]
    fn an_import_writes_an_index_the_sidecar_can_answer_from() {
        let dir = tempfile::TempDir::new().unwrap();
        let root = dir.path();
        fs::create_dir_all(root.join("Addresses")).unwrap();
        fs::create_dir_all(root.join("Locations")).unwrap();

        // The headers carry the byte-order mark the register's CSVs carry.
        fs::write(
            root.join("Locations/Location_59.csv"),
            "\u{feff}LOC_GUID,CSD_CODE,FED_CODE,FED_ENG_NAME,FED_FRE_NAME,ER_CODE,ER_ENG_NAME,ER_FRE_NAME,\
             BG_LATITUDE,BG_LONGITUDE,BF_REPPOINT_LATITUDE,BF_REPPOINT_LONGITUDE\n\
             g1,5955014,59026,Prince George,Prince George,5980,Northeast,Nord-est,49.264,-122.974,49.2641,-122.9741\n\
             g2,5955014,59026,Prince George,Prince George,5980,Northeast,Nord-est,,,49.300,-122.900\n\
             g3,5955014,59026,Prince George,Prince George,5980,Northeast,Nord-est,,,,\n\
             gnowhere,5955014,59026,Prince George,Prince George,5980,Northeast,Nord-est,49.5,-122.5,,\n",
        )
        .unwrap();
        let address_header = "LOC_GUID,ADDR_GUID,APT_NO_LABEL,CIVIC_NO,CIVIC_NO_SUFFIX,OFFICIAL_STREET_NAME,\
                              OFFICIAL_STREET_TYPE,OFFICIAL_STREET_DIR,PROV_CODE,CSD_ENG_NAME,CSD_FRE_NAME,\
                              CSD_TYPE_ENG_CODE,CSD_TYPE_FRE_CODE,MAIL_STREET_NAME,MAIL_STREET_TYPE,\
                              MAIL_STREET_DIR,MAIL_MUN_NAME,MAIL_PROV_ABVN,MAIL_POSTAL_CODE\n";
        fs::write(
            root.join("Addresses/Address_59.csv"),
            format!(
                "\u{feff}{address_header}\
                 g1,a1,,6309,,Dawson,ST,,59,Burnaby,Burnaby,CY,CY,DAWSON,ST,,BURNABY,BC,V5H2A1\n\
                 g2,a2,,12,,Haro,ST,W,59,Vancouver,Vancouver,CY,CY,HARO,ST,W,VANCOUVER,BC,V6Z 1S4\n\
                 missing,a3,,1,,Nowhere,RD,,59,,,CY,CY,NOWHERE,RD,,MORELL,PE,A0A1A0\n\
                 g3,a4,,5,,Blockface,LN,,59,,,CY,CY,BLOCKFACE,LN,,GALLANTS,,A0L1G0\n\
                 gnowhere,a5,,7,,Elsewhere,AVE,,59,\"Division No.  5, Subd. F\",\"Division No.  5, Subd. F\",\
                 CY,CY,ELSEWHERE,AVE,,GANDER,,A1V1V1\n"
            ),
        )
        .unwrap();

        let out = root.join("out/address_points.bin");
        let args = Args {
            extracted: root.to_path_buf(),
            out: out.clone(),
            edition: "2026-06".to_string(),
            edition_was_given: true,
        };
        let report = run(&args).expect("the import runs");
        print_report(&report).expect("the file it wrote reads back");

        assert_eq!(report.rows, 5, "each address row is counted once");
        assert_eq!(report.entries, 3, "the rows with a point, and only those");
        assert_eq!(report.drops.no_location, 1, "a key the locations lack");
        assert_eq!(report.drops.no_point, 1, "a location with no point");

        let index = AddressIndex::open(&out).expect("an index the sidecar can load");
        assert_eq!(index.len(), 3);
        assert_eq!(index.source(), "StatsCan NAR 2026-06");

        let point = index.nearest(49.264, -122.974, 50.0).expect("the house");
        assert_eq!(point.housenumber.as_deref(), Some("6309"));
        assert_eq!(point.street.as_deref(), Some("Dawson Street"));
        assert_eq!(point.city.as_deref(), Some("Burnaby"));
        assert_eq!(point.state.as_deref(), Some("British Columbia"));
        assert_eq!(point.postcode.as_deref(), Some("V5H 2A1"));
        assert_eq!(point.source, "StatsCan NAR 2026-06");

        // The second row has no building point: it sits at its blockface point.
        let point = index
            .nearest(49.300, -122.900, 50.0)
            .expect("the blockface");
        assert_eq!(point.housenumber.as_deref(), Some("12"));
        assert_eq!(point.street.as_deref(), Some("Haro Street W"));
        assert_eq!(point.state.as_deref(), Some("British Columbia"));

        // A quoted subdivision name survives the import, and a blank province
        // cell is filled from the province the file came from.
        let point = index.nearest(49.5, -122.5, 50.0).expect("the third point");
        assert_eq!(point.city.as_deref(), Some("Division No.  5, Subd. F"));
        assert_eq!(
            point.state.as_deref(),
            Some("British Columbia"),
            "file code 59"
        );
        assert_eq!(point.postcode.as_deref(), Some("A1V 1V1"));
    }
}
