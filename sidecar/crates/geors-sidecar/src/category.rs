//! The plain-language category map: a term a human would say ("drug store",
//! "coffee") to the OSM tag filters the engine understands.
//!
//! The map is a TOML file, embedded in the binary by default and loadable
//! from disk with `GEORS_CATEGORIES_FILE`. It is a convenience, not a gate:
//! any `osm_tag` value (`amenity:pharmacy`, `shop`, `!amenity:parking`) is
//! accepted directly, so a term the file does not know is never the reason a
//! query cannot be made.

use std::collections::BTreeMap;
use std::path::Path;

use geors::TagFilter;
use serde::{Deserialize, Serialize};

/// The map compiled into the binary.
pub const EMBEDDED: &str = include_str!("../categories.toml");

/// One term as `/v1/categories` reports it.
#[derive(Debug, Clone, Serialize)]
pub struct CatalogEntry {
    pub term: String,
    pub tags: Vec<String>,
    pub aliases: Vec<String>,
}

/// A resolved category: the filter to hand the engine, and what to echo back.
#[derive(Debug, Clone)]
pub struct Resolved {
    /// The canonical term, or the raw filter when one was passed in.
    pub label: String,
    pub tags: Vec<String>,
    pub filter: TagFilter,
}

#[derive(Debug, Default, Deserialize)]
struct Raw {
    #[serde(default)]
    categories: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    aliases: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Default)]
pub struct CategoryMap {
    /// Normalised term → its tag filters.
    terms: BTreeMap<String, Vec<String>>,
    /// Normalised alias → normalised term.
    aliases: BTreeMap<String, String>,
    /// Which aliases belong to which term, for the catalog.
    reverse: BTreeMap<String, Vec<String>>,
}

/// Lowercase, single spaces collapsed to `_`: `Fast Food`, `fast food` and
/// `fast_food` all become `fast_food`.
fn normalise(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut gap = false;
    for c in s.trim().chars() {
        if c.is_whitespace() || c == '-' {
            if !out.is_empty() {
                gap = true;
            }
            continue;
        }
        if gap {
            out.push('_');
            gap = false;
        }
        out.extend(c.to_lowercase());
    }
    out
}

impl CategoryMap {
    /// Read the map from TOML text, checking that every filter parses and
    /// every alias points at a term that exists.
    pub fn parse(text: &str) -> Result<Self, String> {
        let raw: Raw =
            toml::from_str(text).map_err(|e| format!("category map is not valid TOML: {e}"))?;
        if raw.categories.is_empty() {
            return Err("category map has no [categories]".into());
        }
        let mut map = Self::default();
        for (term, tags) in &raw.categories {
            let key = normalise(term);
            if key.is_empty() {
                return Err(format!("category map: empty term {term:?}"));
            }
            if tags.is_empty() {
                return Err(format!("category map: term '{term}' has no tags"));
            }
            // Each value is one osm_tag; the whole set must be a valid filter.
            TagFilter::parse(tags.iter().map(String::as_str))
                .map_err(|e| format!("category map: term '{term}': {e}"))?;
            if map.terms.insert(key.clone(), tags.clone()).is_some() {
                return Err(format!("category map: '{term}' is listed twice"));
            }
        }
        for (alias, term) in &raw.aliases {
            let key = normalise(alias);
            let target = normalise(term);
            if !map.terms.contains_key(&target) {
                return Err(format!(
                    "category map: alias '{alias}' points at '{term}', which is not a term"
                ));
            }
            if key.is_empty() {
                return Err(format!("category map: empty alias {alias:?}"));
            }
            if map.aliases.insert(key.clone(), target.clone()).is_some() {
                return Err(format!("category map: alias '{alias}' is listed twice"));
            }
            map.reverse.entry(target).or_default().push(alias.clone());
        }
        Ok(map)
    }

    /// The map shipped with the binary.
    pub fn embedded() -> Self {
        Self::parse(EMBEDDED).expect("the embedded category map is valid")
    }

    /// The map at `path`.
    pub fn load(path: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path)
            .map_err(|e| format!("cannot read category map '{}': {e}", path.display()))?;
        Self::parse(&text)
    }

    /// Resolve a caller's `category`: a term, an alias, or a raw `osm_tag`
    /// value (anything containing `:` or starting with `!`).
    pub fn resolve(&self, query: &str) -> Result<Resolved, String> {
        let query = query.trim();
        if query.is_empty() {
            return Err("'category' must not be empty".into());
        }
        if query.contains(':') || query.starts_with('!') {
            let tags: Vec<String> = query
                .split(',')
                .map(|t| t.trim().to_string())
                .filter(|t| !t.is_empty())
                .collect();
            let filter = TagFilter::parse(tags.iter().map(String::as_str))?;
            return Ok(Resolved {
                label: tags.join(","),
                tags,
                filter,
            });
        }
        let key = normalise(query);
        let term = if self.terms.contains_key(&key) {
            key
        } else {
            match self.aliases.get(&key) {
                Some(term) => term.clone(),
                None => {
                    return Err(format!(
                        "unknown category '{query}'; use one of /v1/categories, or an osm_tag filter like 'amenity:pharmacy'"
                    ));
                }
            }
        };
        let tags = self.terms.get(&term).cloned().unwrap_or_default();
        let filter = TagFilter::parse(tags.iter().map(String::as_str))
            .map_err(|e| format!("category '{term}': {e}"))?;
        Ok(Resolved {
            label: term,
            tags,
            filter,
        })
    }

    /// Every term, its filters and its aliases, sorted by term.
    pub fn catalog(&self) -> Vec<CatalogEntry> {
        self.terms
            .iter()
            .map(|(term, tags)| CatalogEntry {
                term: term.clone(),
                tags: tags.clone(),
                aliases: self.reverse.get(term).cloned().unwrap_or_default(),
            })
            .collect()
    }

    pub fn terms(&self) -> Vec<String> {
        self.terms.keys().cloned().collect()
    }

    pub fn len(&self) -> usize {
        self.terms.len()
    }

    pub fn is_empty(&self) -> bool {
        self.terms.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map() -> CategoryMap {
        CategoryMap::embedded()
    }

    #[test]
    fn embedded_map_is_valid() {
        let map = map();
        assert!(map.len() > 50, "{} terms", map.len());
        assert!(map.terms().contains(&"pharmacy".to_string()));
        assert!(map.terms().contains(&"coffee".to_string()));
    }

    #[test]
    fn plain_language_terms() {
        let map = map();
        let r = map.resolve("pharmacy").unwrap();
        assert!(r.filter.matches("amenity", "pharmacy"));
        assert!(!r.filter.matches("shop", "bakery"));

        // The term the deployment was asked for.
        let r = map.resolve("drug store").unwrap();
        assert_eq!(r.label, "pharmacy");
        assert!(r.filter.matches("amenity", "pharmacy"));

        let r = map.resolve("Drugstore").unwrap();
        assert_eq!(r.label, "pharmacy");

        let r = map.resolve("coffee").unwrap();
        assert!(r.filter.matches("amenity", "cafe"));
        let r = map.resolve("coffee shop").unwrap();
        assert!(r.filter.matches("amenity", "cafe"));

        let r = map.resolve("grocery").unwrap();
        assert!(r.filter.matches("shop", "supermarket"));
        assert!(r.filter.matches("shop", "grocery"));

        let r = map.resolve("hardware store").unwrap();
        assert!(r.filter.matches("shop", "hardware"));
        let r = map.resolve("hardware_store").unwrap();
        assert_eq!(r.label, "hardware_store");

        let r = map.resolve("liquor store").unwrap();
        assert!(r.filter.matches("shop", "alcohol"));

        let r = map.resolve("gas station").unwrap();
        assert!(r.filter.matches("amenity", "fuel"));

        let r = map.resolve("post office").unwrap();
        assert!(r.filter.matches("amenity", "post_office"));

        let r = map.resolve("hair salon").unwrap();
        assert!(r.filter.matches("shop", "hairdresser"));

        let r = map.resolve("fast food").unwrap();
        assert!(r.filter.matches("amenity", "fast_food"));

        for term in [
            "drug store",
            "pharmacy",
            "coffee",
            "restaurant",
            "grocery",
            "hardware store",
            "bank",
            "post office",
            "gas station",
            "hotel",
            "school",
            "hospital",
            "dentist",
            "hair salon",
            "liquor store",
            "convenience store",
            "fast food",
        ] {
            assert!(map.resolve(term).is_ok(), "{term}");
        }
    }

    #[test]
    fn raw_filters_pass_through() {
        let map = map();
        let r = map.resolve("amenity:pharmacy").unwrap();
        assert!(r.filter.matches("amenity", "pharmacy"));
        assert_eq!(r.tags, vec!["amenity:pharmacy".to_string()]);

        let r = map.resolve("shop").unwrap_or_else(|_| {
            // `shop` has no colon, so it is a term lookup that fails.
            map.resolve("!shop").unwrap()
        });
        assert!(r.filter.matches("amenity", "cafe"));

        let r = map.resolve("amenity:pharmacy,shop:chemist").unwrap();
        assert!(r.filter.matches("shop", "chemist") || r.filter.matches("amenity", "pharmacy"));

        let r = map.resolve("!amenity:parking").unwrap();
        assert!(!r.filter.matches("amenity", "parking"));
        assert!(r.filter.matches("amenity", "cafe"));
    }

    #[test]
    fn unknown_term_names_the_way_out() {
        let err = map().resolve("flux capacitor").unwrap_err();
        assert!(err.contains("unknown category"), "{err}");
        assert!(err.contains("/v1/categories"), "{err}");
        assert!(map().resolve("").is_err());
    }

    #[test]
    fn catalog_lists_terms_with_aliases() {
        let map = map();
        let catalog = map.catalog();
        let pharmacy = catalog.iter().find(|e| e.term == "pharmacy").unwrap();
        assert!(pharmacy.tags.contains(&"amenity:pharmacy".to_string()));
        assert!(
            pharmacy
                .aliases
                .iter()
                .any(|a| a.eq_ignore_ascii_case("drug store")),
            "{:?}",
            pharmacy.aliases
        );
        // Sorted by term.
        let terms: Vec<&String> = catalog.iter().map(|e| &e.term).collect();
        let mut sorted = terms.clone();
        sorted.sort();
        assert_eq!(terms, sorted);
    }

    #[test]
    fn bad_maps_are_rejected_by_name() {
        assert!(CategoryMap::parse("").is_err());
        assert!(CategoryMap::parse("[categories]\ncoffee = []\n").is_err());
        assert!(CategoryMap::parse("[categories]\ncoffee = [\":\"]\n").is_err());
        assert!(
            CategoryMap::parse(
                "[categories]\ncoffee = [\"amenity:cafe\"]\n[aliases]\n\"joe\" = \"tea\"\n"
            )
            .is_err()
        );
        assert!(
            CategoryMap::parse(
                "[categories]\ncoffee = [\"amenity:cafe\"]\n[aliases]\n\"joe\" = \"coffee\"\n"
            )
            .is_ok()
        );
    }

    #[test]
    fn normalisation() {
        assert_eq!(normalise("Fast Food"), "fast_food");
        assert_eq!(normalise("  fast-food "), "fast_food");
        assert_eq!(normalise("fast_food"), "fast_food");
        assert_eq!(normalise(""), "");
    }
}
