//! Paging across a distance-window.
//!
//! geors caps `limit` and has no `offset`, so a second page is a second query
//! that starts *after* the last thing the first page returned. The cursor
//! carries the sort key of that last item — its distance (or importance, for
//! a box query) and its OSM id as the tie-break — and the radius the page was
//! drawn from, so a follow-up request that omits `radius` still looks at the
//! same window.
//!
//! The cursor is opaque to clients: base64url of a versioned `;`-separated
//! record. It is not signed and carries nothing secret; a client that invents
//! one gets a 400, not a different result.

use std::cmp::Ordering;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use geors::OsmType;

use crate::error::ApiError;
use crate::place::Found;

/// Where an item sits in the result order.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OrderKey {
    pub value: f64,
    pub osm_type: OsmType,
    pub osm_id: i64,
}

impl OrderKey {
    /// Ascending: primary value, then OSM type, then OSM id — total, so two
    /// items never compare equal unless they are the same place. (Not `Ord`:
    /// `f64` is not `Eq`, and a cursor needs a total order over floats.)
    pub fn order(&self, other: &Self) -> Ordering {
        self.value
            .total_cmp(&other.value)
            .then_with(|| self.osm_type.as_str().cmp(other.osm_type.as_str()))
            .then_with(|| self.osm_id.cmp(&other.osm_id))
    }
}

/// What the primary order value means.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortBy {
    /// Nearest first; the window is a radius around a point.
    Distance,
    /// Most important first (`/v1/search/within` with a box and no point).
    Importance,
}

impl SortBy {
    pub fn key(&self, found: &Found) -> OrderKey {
        let value = match self {
            SortBy::Distance => found.distance_m.unwrap_or(f64::INFINITY),
            // Negated so that ascending order is descending importance.
            SortBy::Importance => -(found.place.importance as f64),
        };
        OrderKey {
            value,
            osm_type: found.place.osm_type,
            osm_id: found.place.osm_id,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cursor {
    pub key: OrderKey,
    /// The radius the page was drawn from, when the query had one.
    pub radius: Option<f64>,
}

impl Cursor {
    pub fn encode(&self) -> String {
        let radius = self.radius.map(|r| r.to_string()).unwrap_or_default();
        let raw = format!(
            "1;{};{};{};{radius}",
            self.key.value,
            self.key.osm_type.as_str(),
            self.key.osm_id
        );
        URL_SAFE_NO_PAD.encode(raw)
    }

    pub fn decode(text: &str) -> Result<Self, ApiError> {
        let invalid = || {
            ApiError::bad_request(
                "invalid 'page' cursor (use next_cursor from the previous response)",
            )
        };
        let bytes = URL_SAFE_NO_PAD.decode(text.trim()).map_err(|_| invalid())?;
        let text = String::from_utf8(bytes).map_err(|_| invalid())?;
        let parts: Vec<&str> = text.split(';').collect();
        if parts.len() != 5 || parts[0] != "1" {
            return Err(invalid());
        }
        let value: f64 = parts[1].parse().map_err(|_| invalid())?;
        if !value.is_finite() && value.is_nan() {
            return Err(invalid());
        }
        let osm_type = match parts[2] {
            "N" => OsmType::Node,
            "W" => OsmType::Way,
            "R" => OsmType::Relation,
            _ => return Err(invalid()),
        };
        let osm_id: i64 = parts[3].parse().map_err(|_| invalid())?;
        let radius = match parts[4] {
            "" => None,
            r => Some(r.parse::<f64>().map_err(|_| invalid())?),
        };
        Ok(Cursor {
            key: OrderKey {
                value,
                osm_type,
                osm_id,
            },
            radius,
        })
    }
}

/// Paging parameters for one request.
#[derive(Debug, Clone)]
pub struct PageOptions {
    pub limit: usize,
    pub cursor: Option<Cursor>,
}

/// One page of results plus the cursor for the next.
pub struct Page {
    pub results: Vec<Found>,
    pub next_cursor: Option<String>,
}

/// Sort, drop everything at or before the cursor, take `limit`, and hand back
/// a cursor when there is more to come.
///
/// `window_full` says the upstream query returned as many candidates as it was
/// allowed to — the engine cannot be asked for "the next 500", so a full
/// window is the only evidence that more exist beyond it.
pub fn paginate(
    mut items: Vec<Found>,
    sort: SortBy,
    opts: &PageOptions,
    window_full: bool,
    radius: Option<f64>,
) -> Page {
    items.sort_by(|a, b| sort.key(a).order(&sort.key(b)));
    if let Some(cursor) = opts.cursor {
        items.retain(|f| sort.key(f).order(&cursor.key) == Ordering::Greater);
    }
    let results: Vec<Found> = items.into_iter().take(opts.limit).collect();
    // A full page means there may be more; a full window means the engine had
    // more than it was allowed to return.
    let full_page = !results.is_empty() && results.len() == opts.limit;
    let has_more = full_page || (window_full && !results.is_empty());
    let next_cursor = has_more.then(|| {
        let key = sort.key(results.last().expect("non-empty"));
        Cursor {
            key,
            radius: opts.cursor.and_then(|c| c.radius).or(radius),
        }
        .encode()
    });
    Page {
        results,
        next_cursor,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::place::tests::found;

    fn page_of(ids: &[i64], sort: SortBy, opts: &PageOptions, window_full: bool) -> Page {
        let items = ids
            .iter()
            .map(|id| found(*id, "amenity:pharmacy", *id as f64 * 100.0))
            .collect();
        paginate(items, sort, opts, window_full, Some(1_000.0))
    }

    #[test]
    fn cursor_round_trip() {
        for (value, osm_type, id, radius) in [
            (213.4f64, OsmType::Node, 123456i64, Some(500.0f64)),
            (0.0, OsmType::Way, 1, None),
            (f64::INFINITY, OsmType::Relation, 9, Some(5_000.0)),
        ] {
            let cursor = Cursor {
                key: OrderKey {
                    value,
                    osm_type,
                    osm_id: id,
                },
                radius,
            };
            let decoded = Cursor::decode(&cursor.encode()).unwrap();
            assert_eq!(decoded.key.osm_type, osm_type);
            assert_eq!(decoded.key.osm_id, id);
            assert_eq!(decoded.radius, radius);
            assert_eq!(decoded.key.value, value);
        }
    }

    #[test]
    fn cursor_is_opaque_and_checked() {
        let cursor = Cursor {
            key: OrderKey {
                value: 1.5,
                osm_type: OsmType::Node,
                osm_id: 7,
            },
            radius: Some(250.0),
        };
        let encoded = cursor.encode();
        assert!(!encoded.contains(';'), "{encoded}");
        assert!(!encoded.contains("1.5"), "{encoded}");
        for bad in ["", "not-base64!!", "MQ", "MTt4", "d3Jvbmc"] {
            assert!(Cursor::decode(bad).is_err(), "{bad}");
        }
        let tampered = URL_SAFE_NO_PAD.encode("2;1.5;N;7;250");
        assert!(Cursor::decode(&tampered).is_err());
    }

    #[test]
    fn ordering_breaks_distance_ties_by_id() {
        let a = OrderKey {
            value: 10.0,
            osm_type: OsmType::Node,
            osm_id: 2,
        };
        let b = OrderKey {
            value: 10.0,
            osm_type: OsmType::Node,
            osm_id: 1,
        };
        assert_eq!(a.order(&b), Ordering::Greater);
        assert_eq!(a.order(&a), Ordering::Equal);
        let node = OrderKey {
            value: 10.0,
            osm_type: OsmType::Node,
            osm_id: 9,
        };
        let way = OrderKey {
            value: 10.0,
            osm_type: OsmType::Way,
            osm_id: 1,
        };
        assert_eq!(node.order(&way), Ordering::Less, "N before W");
    }

    #[test]
    fn first_page_then_next() {
        let opts = PageOptions {
            limit: 2,
            cursor: None,
        };
        let page = page_of(&[3, 1, 2], SortBy::Distance, &opts, true);
        assert_eq!(
            page.results
                .iter()
                .map(|f| f.place.osm_id)
                .collect::<Vec<_>>(),
            vec![1, 2]
        );
        let cursor = Cursor::decode(page.next_cursor.as_deref().unwrap()).unwrap();
        assert_eq!(cursor.key.osm_id, 2);
        assert_eq!(cursor.radius, Some(1_000.0));

        let opts = PageOptions {
            limit: 2,
            cursor: Some(cursor),
        };
        let page = page_of(&[3, 1, 2], SortBy::Distance, &opts, false);
        assert_eq!(
            page.results
                .iter()
                .map(|f| f.place.osm_id)
                .collect::<Vec<_>>(),
            vec![3]
        );
        // Two items in a three-item set, one left: the page is short and the
        // window was not full, so this is the end.
        assert_eq!(page.next_cursor, None);
    }

    #[test]
    fn a_full_window_promises_more() {
        let opts = PageOptions {
            limit: 2,
            cursor: None,
        };
        let page = page_of(&[1, 2], SortBy::Distance, &opts, true);
        assert!(page.next_cursor.is_some());
        // ... and with a cursor at the last item, an empty page ends it.
        let cursor = Cursor::decode(page.next_cursor.as_deref().unwrap()).unwrap();
        let opts = PageOptions {
            limit: 2,
            cursor: Some(cursor),
        };
        let page = page_of(&[1, 2], SortBy::Distance, &opts, true);
        assert!(page.results.is_empty());
        assert_eq!(page.next_cursor, None);
    }

    #[test]
    fn importance_sort_is_descending() {
        let opts = PageOptions {
            limit: 3,
            cursor: None,
        };
        let page = page_of(&[1, 2, 3], SortBy::Importance, &opts, false);
        // `found()` sets importance from the id, so the highest id comes first.
        assert_eq!(page.results[0].place.osm_id, 3);
    }
}
