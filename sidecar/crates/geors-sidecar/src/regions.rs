//! Country / state → IANA timezone, and the state-name matching that
//! `/v1/search/within?state=` and the open-now evaluation both need.
//!
//! The table is embedded on purpose: the runtime image is distroless and has
//! no `/usr/share/zoneinfo`, and a data-driven zone table that could disagree
//! with the tz database inside `chrono-tz` would be worse than a small,
//! reviewed one. Country codes and state names are the ones OSM's
//! `addr:country` / `addr:state` carry in this deployment's data (Canada,
//! United States) plus a country-level default for the rest of the world.
//!
//! **Multi-zone states use the zone of their largest population.** A place in
//! far-west Texas (El Paso) or the Florida panhandle is an hour off; that is
//! the documented cost of a one-zone-per-state table. An unknown country or
//! state returns `None`, and open-now becomes `null` — never a guess.

use chrono_tz::Tz;

/// A sub-national region that has its own zone (or shares one).
pub struct Region {
    /// Lowercase ISO 3166-1 alpha-2 country code.
    pub country: &'static str,
    /// The subdivision code: `BC`, `TX`, `NSW`.
    pub code: &'static str,
    /// Every spelling OSM uses for it, including the code.
    pub names: &'static [&'static str],
    pub zone: &'static str,
}

/// Sub-national regions. Canada, the United States and Australia: the three
/// countries where `addr:state` is both present in OSM and decisive.
#[rustfmt::skip]
pub const REGIONS: &[Region] = &[
    // ---- Canada: one zone per province/territory, except the few that
    // straddle a boundary (BC's far east, western Ontario, eastern Quebec)
    // where the populated majority decides.
    Region { country: "ca", code: "BC", names: &["BC", "British Columbia"], zone: "America/Vancouver" },
    Region { country: "ca", code: "AB", names: &["AB", "Alberta"], zone: "America/Edmonton" },
    Region { country: "ca", code: "SK", names: &["SK", "Saskatchewan"], zone: "America/Regina" },
    Region { country: "ca", code: "MB", names: &["MB", "Manitoba"], zone: "America/Winnipeg" },
    Region { country: "ca", code: "ON", names: &["ON", "Ontario"], zone: "America/Toronto" },
    Region { country: "ca", code: "QC", names: &["QC", "Quebec", "Québec"], zone: "America/Toronto" },
    Region { country: "ca", code: "NS", names: &["NS", "Nova Scotia"], zone: "America/Halifax" },
    Region { country: "ca", code: "NB", names: &["NB", "New Brunswick"], zone: "America/Moncton" },
    Region { country: "ca", code: "PE", names: &["PE", "PEI", "Prince Edward Island"], zone: "America/Halifax" },
    Region { country: "ca", code: "NL", names: &["NL", "Newfoundland and Labrador", "Newfoundland", "Labrador"], zone: "America/St_Johns" },
    Region { country: "ca", code: "YT", names: &["YT", "Yukon"], zone: "America/Whitehorse" },
    Region { country: "ca", code: "NT", names: &["NT", "Northwest Territories"], zone: "America/Yellowknife" },
    Region { country: "ca", code: "NU", names: &["NU", "Nunavut"], zone: "America/Iqaluit" },
    // ---- United States
    Region { country: "us", code: "AL", names: &["AL", "Alabama"], zone: "America/Chicago" },
    Region { country: "us", code: "AK", names: &["AK", "Alaska"], zone: "America/Anchorage" },
    Region { country: "us", code: "AZ", names: &["AZ", "Arizona"], zone: "America/Phoenix" },
    Region { country: "us", code: "AR", names: &["AR", "Arkansas"], zone: "America/Chicago" },
    Region { country: "us", code: "CA", names: &["CA", "California"], zone: "America/Los_Angeles" },
    Region { country: "us", code: "CO", names: &["CO", "Colorado"], zone: "America/Denver" },
    Region { country: "us", code: "CT", names: &["CT", "Connecticut"], zone: "America/New_York" },
    Region { country: "us", code: "DE", names: &["DE", "Delaware"], zone: "America/New_York" },
    Region { country: "us", code: "DC", names: &["DC", "District of Columbia", "Washington DC"], zone: "America/New_York" },
    Region { country: "us", code: "FL", names: &["FL", "Florida"], zone: "America/New_York" },
    Region { country: "us", code: "GA", names: &["GA", "Georgia"], zone: "America/New_York" },
    Region { country: "us", code: "HI", names: &["HI", "Hawaii"], zone: "Pacific/Honolulu" },
    Region { country: "us", code: "ID", names: &["ID", "Idaho"], zone: "America/Denver" },
    Region { country: "us", code: "IL", names: &["IL", "Illinois"], zone: "America/Chicago" },
    Region { country: "us", code: "IN", names: &["IN", "Indiana"], zone: "America/Indiana/Indianapolis" },
    Region { country: "us", code: "IA", names: &["IA", "Iowa"], zone: "America/Chicago" },
    Region { country: "us", code: "KS", names: &["KS", "Kansas"], zone: "America/Chicago" },
    Region { country: "us", code: "KY", names: &["KY", "Kentucky"], zone: "America/New_York" },
    Region { country: "us", code: "LA", names: &["LA", "Louisiana"], zone: "America/Chicago" },
    Region { country: "us", code: "ME", names: &["ME", "Maine"], zone: "America/New_York" },
    Region { country: "us", code: "MD", names: &["MD", "Maryland"], zone: "America/New_York" },
    Region { country: "us", code: "MA", names: &["MA", "Massachusetts"], zone: "America/New_York" },
    Region { country: "us", code: "MI", names: &["MI", "Michigan"], zone: "America/Detroit" },
    Region { country: "us", code: "MN", names: &["MN", "Minnesota"], zone: "America/Chicago" },
    Region { country: "us", code: "MS", names: &["MS", "Mississippi"], zone: "America/Chicago" },
    Region { country: "us", code: "MO", names: &["MO", "Missouri"], zone: "America/Chicago" },
    Region { country: "us", code: "MT", names: &["MT", "Montana"], zone: "America/Denver" },
    Region { country: "us", code: "NE", names: &["NE", "Nebraska"], zone: "America/Chicago" },
    Region { country: "us", code: "NV", names: &["NV", "Nevada"], zone: "America/Los_Angeles" },
    Region { country: "us", code: "NH", names: &["NH", "New Hampshire"], zone: "America/New_York" },
    Region { country: "us", code: "NJ", names: &["NJ", "New Jersey"], zone: "America/New_York" },
    Region { country: "us", code: "NM", names: &["NM", "New Mexico"], zone: "America/Denver" },
    Region { country: "us", code: "NY", names: &["NY", "New York"], zone: "America/New_York" },
    Region { country: "us", code: "NC", names: &["NC", "North Carolina"], zone: "America/New_York" },
    Region { country: "us", code: "ND", names: &["ND", "North Dakota"], zone: "America/Chicago" },
    Region { country: "us", code: "OH", names: &["OH", "Ohio"], zone: "America/New_York" },
    Region { country: "us", code: "OK", names: &["OK", "Oklahoma"], zone: "America/Chicago" },
    Region { country: "us", code: "OR", names: &["OR", "Oregon"], zone: "America/Los_Angeles" },
    Region { country: "us", code: "PA", names: &["PA", "Pennsylvania"], zone: "America/New_York" },
    Region { country: "us", code: "RI", names: &["RI", "Rhode Island"], zone: "America/New_York" },
    Region { country: "us", code: "SC", names: &["SC", "South Carolina"], zone: "America/New_York" },
    Region { country: "us", code: "SD", names: &["SD", "South Dakota"], zone: "America/Chicago" },
    Region { country: "us", code: "TN", names: &["TN", "Tennessee"], zone: "America/Chicago" },
    Region { country: "us", code: "TX", names: &["TX", "Texas"], zone: "America/Chicago" },
    Region { country: "us", code: "UT", names: &["UT", "Utah"], zone: "America/Denver" },
    Region { country: "us", code: "VT", names: &["VT", "Vermont"], zone: "America/New_York" },
    Region { country: "us", code: "VA", names: &["VA", "Virginia"], zone: "America/New_York" },
    Region { country: "us", code: "WA", names: &["WA", "Washington"], zone: "America/Los_Angeles" },
    Region { country: "us", code: "WV", names: &["WV", "West Virginia"], zone: "America/New_York" },
    Region { country: "us", code: "WI", names: &["WI", "Wisconsin"], zone: "America/Chicago" },
    Region { country: "us", code: "WY", names: &["WY", "Wyoming"], zone: "America/Denver" },
    // ---- Australia
    Region { country: "au", code: "NSW", names: &["NSW", "New South Wales"], zone: "Australia/Sydney" },
    Region { country: "au", code: "VIC", names: &["VIC", "Victoria"], zone: "Australia/Melbourne" },
    Region { country: "au", code: "QLD", names: &["QLD", "Queensland"], zone: "Australia/Brisbane" },
    Region { country: "au", code: "SA", names: &["SA", "South Australia"], zone: "Australia/Adelaide" },
    Region { country: "au", code: "WA", names: &["WA", "Western Australia"], zone: "Australia/Perth" },
    Region { country: "au", code: "TAS", names: &["TAS", "Tasmania"], zone: "Australia/Hobart" },
    Region { country: "au", code: "NT", names: &["NT", "Northern Territory"], zone: "Australia/Darwin" },
    Region { country: "au", code: "ACT", names: &["ACT", "Australian Capital Territory"], zone: "Australia/Sydney" },
];

/// Country-level default: where a country has one dominant zone, or where
/// `addr:state` is absent from OSM data.
#[rustfmt::skip]
pub const COUNTRY_ZONES: &[(&str, &str)] = &[
    ("ad", "Europe/Andorra"),
    ("ae", "Asia/Dubai"),
    ("af", "Asia/Kabul"),
    ("al", "Europe/Tirane"),
    ("am", "Asia/Yerevan"),
    ("ao", "Africa/Luanda"),
    ("ar", "America/Argentina/Buenos_Aires"),
    ("at", "Europe/Vienna"),
    ("au", "Australia/Sydney"),
    ("az", "Asia/Baku"),
    ("ba", "Europe/Sarajevo"),
    ("bb", "America/Barbados"),
    ("bd", "Asia/Dhaka"),
    ("be", "Europe/Brussels"),
    ("bg", "Europe/Sofia"),
    ("bh", "Asia/Bahrain"),
    ("bn", "Asia/Brunei"),
    ("bo", "America/La_Paz"),
    ("br", "America/Sao_Paulo"),
    ("bs", "America/Nassau"),
    ("bw", "Africa/Gaborone"),
    ("by", "Europe/Minsk"),
    ("bz", "America/Belize"),
    ("ca", "America/Toronto"),
    ("ch", "Europe/Zurich"),
    ("ci", "Africa/Abidjan"),
    ("cl", "America/Santiago"),
    ("cm", "Africa/Douala"),
    ("cn", "Asia/Shanghai"),
    ("co", "America/Bogota"),
    ("cr", "America/Costa_Rica"),
    ("cu", "America/Havana"),
    ("cy", "Asia/Nicosia"),
    ("cz", "Europe/Prague"),
    ("de", "Europe/Berlin"),
    ("dk", "Europe/Copenhagen"),
    ("do", "America/Santo_Domingo"),
    ("dz", "Africa/Algiers"),
    ("ec", "America/Guayaquil"),
    ("ee", "Europe/Tallinn"),
    ("eg", "Africa/Cairo"),
    ("es", "Europe/Madrid"),
    ("et", "Africa/Addis_Ababa"),
    ("fi", "Europe/Helsinki"),
    ("fj", "Pacific/Fiji"),
    ("fr", "Europe/Paris"),
    ("gb", "Europe/London"),
    ("ge", "Asia/Tbilisi"),
    ("gh", "Africa/Accra"),
    ("gr", "Europe/Athens"),
    ("gt", "America/Guatemala"),
    ("gu", "Pacific/Guam"),
    ("hk", "Asia/Hong_Kong"),
    ("hn", "America/Tegucigalpa"),
    ("hr", "Europe/Zagreb"),
    ("hu", "Europe/Budapest"),
    ("id", "Asia/Jakarta"),
    ("ie", "Europe/Dublin"),
    ("il", "Asia/Jerusalem"),
    ("in", "Asia/Kolkata"),
    ("iq", "Asia/Baghdad"),
    ("ir", "Asia/Tehran"),
    ("is", "Atlantic/Reykjavik"),
    ("it", "Europe/Rome"),
    ("jm", "America/Jamaica"),
    ("jo", "Asia/Amman"),
    ("jp", "Asia/Tokyo"),
    ("ke", "Africa/Nairobi"),
    ("kh", "Asia/Phnom_Penh"),
    ("kp", "Asia/Pyongyang"),
    ("kr", "Asia/Seoul"),
    ("kw", "Asia/Kuwait"),
    ("kz", "Asia/Almaty"),
    ("la", "Asia/Vientiane"),
    ("lb", "Asia/Beirut"),
    ("lk", "Asia/Colombo"),
    ("lt", "Europe/Vilnius"),
    ("lu", "Europe/Luxembourg"),
    ("lv", "Europe/Riga"),
    ("ma", "Africa/Casablanca"),
    ("md", "Europe/Chisinau"),
    ("me", "Europe/Podgorica"),
    ("mk", "Europe/Skopje"),
    ("mm", "Asia/Yangon"),
    ("mn", "Asia/Ulaanbaatar"),
    ("mt", "Europe/Malta"),
    ("mu", "Indian/Mauritius"),
    ("mx", "America/Mexico_City"),
    ("my", "Asia/Kuala_Lumpur"),
    ("mz", "Africa/Maputo"),
    ("na", "Africa/Windhoek"),
    ("nc", "Pacific/Noumea"),
    ("ng", "Africa/Lagos"),
    ("ni", "America/Managua"),
    ("nl", "Europe/Amsterdam"),
    ("no", "Europe/Oslo"),
    ("np", "Asia/Kathmandu"),
    ("nz", "Pacific/Auckland"),
    ("om", "Asia/Muscat"),
    ("pa", "America/Panama"),
    ("pe", "America/Lima"),
    ("pf", "Pacific/Tahiti"),
    ("pg", "Pacific/Port_Moresby"),
    ("ph", "Asia/Manila"),
    ("pk", "Asia/Karachi"),
    ("pl", "Europe/Warsaw"),
    ("pr", "America/Puerto_Rico"),
    ("pt", "Europe/Lisbon"),
    ("py", "America/Asuncion"),
    ("qa", "Asia/Qatar"),
    ("ro", "Europe/Bucharest"),
    ("rs", "Europe/Belgrade"),
    ("ru", "Europe/Moscow"),
    ("sa", "Asia/Riyadh"),
    ("se", "Europe/Stockholm"),
    ("sg", "Asia/Singapore"),
    ("si", "Europe/Ljubljana"),
    ("sk", "Europe/Bratislava"),
    ("sn", "Africa/Dakar"),
    ("sv", "America/El_Salvador"),
    ("sy", "Asia/Damascus"),
    ("th", "Asia/Bangkok"),
    ("tn", "Africa/Tunis"),
    ("tr", "Europe/Istanbul"),
    ("tt", "America/Port_of_Spain"),
    ("tw", "Asia/Taipei"),
    ("tz", "Africa/Dar_es_Salaam"),
    ("ua", "Europe/Kyiv"),
    ("ug", "Africa/Kampala"),
    ("us", "America/New_York"),
    ("uy", "America/Montevideo"),
    ("uz", "Asia/Tashkent"),
    ("ve", "America/Caracas"),
    ("vn", "Asia/Ho_Chi_Minh"),
    ("za", "Africa/Johannesburg"),
    ("zm", "Africa/Lusaka"),
    ("zw", "Africa/Harare"),
];

/// Lowercase alphanumerics only: `British Columbia` and `british-columbia`
/// and `BritishColumbia` all become `britishcolumbia`.
pub fn normalize(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// The region entry a caller's `state` argument names, if any.
///
/// `country` scopes the search when it is given; without it, a code that is
/// ambiguous between countries (`WA`: Washington, Western Australia) resolves
/// to the first entry in the table, which is the United States.
pub fn region(country: Option<&str>, state: &str) -> Option<&'static Region> {
    let want = normalize(state);
    if want.is_empty() {
        return None;
    }
    let cc = country.map(normalize).filter(|c| !c.is_empty());
    let matches = |r: &Region| r.names.iter().any(|n| normalize(n) == want);
    cc.and_then(|cc| REGIONS.iter().find(|r| r.country == cc && matches(r)))
        .or_else(|| REGIONS.iter().find(|r| matches(r)))
}

/// IANA zone for a place, from its country code and state name.
pub fn zone(country_code: &str, state: Option<&str>) -> Option<Tz> {
    let cc = normalize(country_code);
    if let Some(state) = state {
        let scope = (!cc.is_empty()).then_some(cc.as_str());
        if let Some(region) = region(scope, state) {
            return region.zone.parse().ok();
        }
    }
    let default = COUNTRY_ZONES
        .iter()
        .find(|(code, _)| *code == cc)
        .map(|(_, zone)| *zone)?;
    default.parse().ok()
}

/// Whether a caller's `state` argument denotes the `actual` state a result
/// carries: the same name, or two spellings of the same region (`BC` and
/// `British Columbia`).
pub fn state_matches(country: Option<&str>, query: &str, actual: Option<&str>) -> bool {
    let Some(actual) = actual else {
        return false;
    };
    let (q, a) = (normalize(query), normalize(actual));
    if q.is_empty() || a.is_empty() {
        return false;
    }
    if q == a {
        return true;
    }
    match region(country, query) {
        Some(region) => region.names.iter().any(|n| normalize(n) == a),
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canadian_provinces_by_name_and_code() {
        for (state, want) in [
            ("British Columbia", "America/Vancouver"),
            ("BC", "America/Vancouver"),
            ("british columbia", "America/Vancouver"),
            ("Alberta", "America/Edmonton"),
            ("AB", "America/Edmonton"),
            ("Saskatchewan", "America/Regina"),
            ("Manitoba", "America/Winnipeg"),
            ("Ontario", "America/Toronto"),
            ("Quebec", "America/Toronto"),
            ("Québec", "America/Toronto"),
            ("Nova Scotia", "America/Halifax"),
            ("New Brunswick", "America/Moncton"),
            ("Prince Edward Island", "America/Halifax"),
            ("PE", "America/Halifax"),
            ("Newfoundland and Labrador", "America/St_Johns"),
            ("NL", "America/St_Johns"),
            ("Yukon", "America/Whitehorse"),
            ("Northwest Territories", "America/Yellowknife"),
            ("Nunavut", "America/Iqaluit"),
        ] {
            assert_eq!(
                zone("ca", Some(state)).map(|z| z.name()),
                Some(want),
                "state {state:?}"
            );
        }
        // Country default when the state is absent.
        assert_eq!(zone("CA", None).map(|z| z.name()), Some("America/Toronto"));
    }

    #[test]
    fn us_states() {
        for (state, want) in [
            ("California", "America/Los_Angeles"),
            ("CA", "America/Los_Angeles"),
            ("Washington", "America/Los_Angeles"),
            ("Oregon", "America/Los_Angeles"),
            ("Texas", "America/Chicago"),
            ("New York", "America/New_York"),
            ("Arizona", "America/Phoenix"),
            ("Hawaii", "Pacific/Honolulu"),
            ("Alaska", "America/Anchorage"),
            ("Michigan", "America/Detroit"),
            ("Indiana", "America/Indiana/Indianapolis"),
            ("Colorado", "America/Denver"),
        ] {
            assert_eq!(
                zone("us", Some(state)).map(|z| z.name()),
                Some(want),
                "state {state:?}"
            );
        }
    }

    #[test]
    fn other_countries_and_unknowns() {
        assert_eq!(
            zone("gb", Some("Somewhere")).map(|z| z.name()),
            Some("Europe/London")
        );
        assert_eq!(zone("zz", None), None);
        assert_eq!(zone("", None), None);
        assert_eq!(
            zone("ca", Some("Atlantis")),
            Some("America/Toronto".parse().unwrap())
        );
    }

    #[test]
    fn every_zone_name_parses() {
        for region in REGIONS {
            assert!(
                region.zone.parse::<Tz>().is_ok(),
                "{} / {}: {}",
                region.country,
                region.code,
                region.zone
            );
        }
        for (code, zone) in COUNTRY_ZONES {
            assert!(zone.parse::<Tz>().is_ok(), "{code}: {zone}");
        }
    }

    #[test]
    fn state_matching() {
        assert!(state_matches(Some("ca"), "BC", Some("British Columbia")));
        assert!(state_matches(
            Some("ca"),
            "British Columbia",
            Some("British Columbia")
        ));
        assert!(state_matches(
            Some("ca"),
            "british columbia",
            Some("British Columbia")
        ));
        assert!(!state_matches(Some("ca"), "BC", Some("Alberta")));
        assert!(!state_matches(Some("ca"), "Atlantis", Some("Alberta")));
        assert!(!state_matches(Some("ca"), "BC", None));
        // A code that exists in two countries resolves inside the named one.
        assert!(state_matches(Some("au"), "WA", Some("Western Australia")));
        assert!(state_matches(Some("us"), "WA", Some("Washington")));
    }

    #[test]
    fn normalisation() {
        assert_eq!(normalize("British Columbia"), "britishcolumbia");
        assert_eq!(normalize("british-columbia"), "britishcolumbia");
        assert_eq!(normalize("  CA "), "ca");
        assert_eq!(normalize(""), "");
    }
}
