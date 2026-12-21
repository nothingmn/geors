//! `opening_hours` evaluation, tri-state.
//!
//! `Some(true)` = open by the parsed schedule, `Some(false)` = closed by it,
//! `None` = the value is absent, empty, or uses syntax this parser does not
//! cover. The contract's rule is that an unparsed value is *unknown*, never
//! "closed": a place with hours we cannot read is not asserted to be shut.
//!
//! Covered (the forms that dominate OSM for shops and services): rules
//! separated by `;`, day selectors (`Mo`, `Mo-Fr`, `Fr-Mo`, `Mo,We,Fr`,
//! `Su-Mo`), calendar-date selectors (`Dec 25`, `Dec 25-Jan 01`, `Dec
//! 24-26`), time lists (`09:00-12:00,13:00-18:00`), `24/7`, `off`/`closed`,
//! intervals that cross midnight (`Fr,Sa 18:00-02:00`, `18:00-26:00`),
//! `PH` (public holidays) and quoted comments.
//!
//! Not covered, deliberately, and therefore `None`: `sunrise`/`sunset`,
//! open-ended times (`09:00+`), `week 1-5/2`, `easter`, month-only selectors
//! and free text. A schedule that mixes covered and uncovered syntax is
//! `None` as a whole — silently dropping the part we cannot read could turn
//! a closed place into an open one.
//!
//! `PH` selectors are parsed and then ignored: the sidecar carries no public
//! holiday calendar, so it cannot know whether one applies today. Ignoring
//! them leaves ordinary days exactly right and holiday overrides unsaid,
//! which is the reading `playbooks/06-wrapper-design.md` asks for. A value
//! whose *only* content is a `PH` rule says nothing about an ordinary day and
//! is `None`.

use chrono::{Datelike, NaiveDate, NaiveDateTime, Timelike};

/// Minutes in one day, and in one (OSM) week; Monday is day 0.
const DAY: u32 = 1_440;
const WEEK: u32 = 7 * DAY;

/// Whether `spec` says the place is open at `local` (the place's own wall
/// clock), or `None` when that cannot be decided from the string.
///
/// Rules are evaluated in written order and the last one with an opinion
/// wins, which is what the OSM specification asks for and what makes
/// `Mo-Fr 09:00-17:00; Dec 25 off` correct on the 25th.
pub fn is_open(spec: &str, local: NaiveDateTime) -> Option<bool> {
    let rules = parse(spec)?;
    let date = local.date();
    let minute = local.time().num_seconds_from_midnight() / 60;
    let mut verdict = None;
    let mut dated_or_weekly = false;
    for rule in &rules {
        if !matches!(rule, Rule::PublicHoliday) {
            dated_or_weekly = true;
        }
        if let Some(open) = rule.opinion(date, minute) {
            verdict = Some(open);
        }
    }
    match verdict {
        Some(open) => Some(open),
        // A well-formed schedule that no rule covers is closed — unless the
        // only thing it said was `PH`, which says nothing about today.
        None if dated_or_weekly => Some(false),
        None => None,
    }
}

/// Whether a value can be decided at all (for tests and diagnostics).
pub fn parses(spec: &str) -> bool {
    parse(spec).is_some()
}

#[derive(Debug, Clone)]
enum Rule {
    /// Weekday selector: which weekdays are declared, and the open intervals
    /// in minutes from the start of the week. An interval may run past the
    /// end of its day (`Fr 18:00-02:00` → 10_800..11_320).
    Weekly {
        declared: [bool; 7],
        open: Vec<(u32, u32)>,
    },
    /// Calendar-date selector: inclusive `(month, day)` ranges (which may
    /// wrap over New Year) and the open intervals, minutes from midnight.
    Dated {
        ranges: Vec<((u32, u32), (u32, u32))>,
        open: Vec<(u32, u32)>,
    },
    /// `PH ...`: never has an opinion (no holiday calendar available).
    PublicHoliday,
}

impl Rule {
    fn opinion(&self, date: NaiveDate, minute: u32) -> Option<bool> {
        match self {
            Rule::Weekly { declared, open } => {
                let day = date.weekday().num_days_from_monday();
                let t = day * DAY + minute;
                let covered = open
                    .iter()
                    .any(|&(a, b)| in_span(a, b, t) || in_span(a, b, t + WEEK));
                let from = day * DAY;
                let applies = declared[day as usize]
                    || open.iter().any(|&(a, b)| {
                        overlaps(a, b, from, from + DAY)
                            || overlaps(a, b, from + WEEK, from + WEEK + DAY)
                    });
                applies.then_some(covered)
            }
            Rule::Dated { ranges, open } => {
                let today = (date.month(), date.day());
                let covered = |m: u32| {
                    open.iter().any(|&(a, b)| {
                        let b = if b <= a { b + DAY } else { b };
                        in_span(a, b, m) || in_span(a, b, m + DAY)
                    })
                };
                if ranges.iter().any(|&(a, b)| in_range(today, a, b)) {
                    return Some(covered(minute));
                }
                // An interval may have started yesterday and still be running.
                if let Some(previous) = date.pred_opt()
                    && ranges
                        .iter()
                        .any(|&(a, b)| in_range((previous.month(), previous.day()), a, b))
                    && covered(minute + DAY)
                {
                    return Some(true);
                }
                None
            }
            Rule::PublicHoliday => None,
        }
    }
}

/// `a <= x < b`, tolerating an interval that runs backwards by wrapping.
fn in_span(a: u32, b: u32, x: u32) -> bool {
    if b >= a {
        a <= x && x < b
    } else {
        x >= a || x < b
    }
}

fn overlaps(a: u32, b: u32, from: u32, to: u32) -> bool {
    a < to && from < b
}

/// A `(month, day)` in an inclusive range that may wrap over New Year.
fn in_range(day: (u32, u32), start: (u32, u32), end: (u32, u32)) -> bool {
    let key = |d: (u32, u32)| d.0 * 100 + d.1;
    let (d, s, e) = (key(day), key(start), key(end));
    if s <= e {
        s <= d && d <= e
    } else {
        d >= s || d <= e
    }
}

// ---------------------------------------------------------------- parsing

fn parse(spec: &str) -> Option<Vec<Rule>> {
    let spec = strip_comments(spec);
    let mut rules = Vec::new();
    for part in spec.split(';') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        rules.extend(parse_rule(part)?);
    }
    if rules.is_empty() { None } else { Some(rules) }
}

/// Drop `"..."` comments: OSM puts free text in double quotes and it is never
/// part of the syntax.
fn strip_comments(spec: &str) -> String {
    let mut out = String::with_capacity(spec.len());
    let mut quoted = false;
    for c in spec.chars() {
        match c {
            '"' => quoted = !quoted,
            _ if !quoted => out.push(c),
            _ => {}
        }
    }
    out
}

fn parse_rule(raw: &str) -> Option<Vec<Rule>> {
    // `A || B`: B is a fallback for readers that cannot do A. We can read A
    // whenever it is readable at all, so A is the answer.
    let raw = raw.split("||").next().unwrap_or("").trim();
    if raw.is_empty() {
        return None;
    }
    if compact(raw).eq_ignore_ascii_case("24/7") {
        return Some(vec![Rule::Weekly {
            declared: [true; 7],
            open: vec![(0, WEEK)],
        }]);
    }
    let tokens: Vec<&str> = raw.split_whitespace().collect();
    let mut selector = None;
    let mut used = 0;
    for i in (1..=tokens.len()).rev() {
        if let Some(sel) = parse_selector(&compact(&tokens[..i].join(" "))) {
            selector = Some(sel);
            used = i;
            break;
        }
    }
    let value = parse_value(&compact(&tokens[used..].join(" ")))?;

    match selector {
        Some(Selector::PublicHoliday) => Some(vec![Rule::PublicHoliday]),
        Some(Selector::Items(items)) => {
            // One rule per kind of selector, not one per day: `Fr,Sa
            // 18:00-02:00` is a single rule whose Friday interval runs into
            // Saturday, and splitting it per day would let the Saturday part
            // claim "closed" at 01:00 — before the Friday spill is seen.
            let mut declared = [false; 7];
            let mut ranges = Vec::new();
            for item in items {
                match item {
                    Item::Weekday(from, to) => {
                        for day in each_day(from, to) {
                            declared[day as usize] = true;
                        }
                    }
                    Item::Date(start, end) => ranges.push((start, end)),
                }
            }
            let mut rules = Vec::new();
            if declared.iter().any(|day| *day) {
                // A weekday selector with no time means all day.
                let open = match &value {
                    Value::Empty => vec![(0, DAY)],
                    other => intervals(other),
                };
                rules.push(Rule::Weekly {
                    declared,
                    open: weekly_spans(&declared, &open),
                });
            }
            if !ranges.is_empty() {
                // A date selector with no time means closed all day.
                rules.push(Rule::Dated {
                    ranges,
                    open: intervals(&value),
                });
            }
            Some(rules)
        }
        None => match value {
            Value::Empty => None,
            Value::Off => Some(vec![Rule::Weekly {
                declared: [true; 7],
                open: Vec::new(),
            }]),
            Value::Times(_) => {
                let open = weekly_spans(&[true; 7], &intervals(&value));
                Some(vec![Rule::Weekly {
                    declared: [true; 7],
                    open,
                }])
            }
        },
    }
}

/// The intervals themselves; an empty value has none.
fn intervals(value: &Value) -> Vec<(u32, u32)> {
    match value {
        Value::Times(list) => list.clone(),
        _ => Vec::new(),
    }
}

/// Absolute minutes-of-week spans: one span per declared day per interval, so
/// an interval that runs past midnight simply ends past the day's boundary —
/// `Fr 18:00-02:00` is `10_800..11_320`, which covers Saturday's first two
/// hours without claiming Saturday morning or Friday midnight.
fn weekly_spans(declared: &[bool; 7], intervals: &[(u32, u32)]) -> Vec<(u32, u32)> {
    let mut out = Vec::with_capacity(7 * intervals.len());
    for day in 0..7u32 {
        if !declared[day as usize] {
            continue;
        }
        let base = day * DAY;
        for &(start, end) in intervals {
            let end = if end <= start { end + DAY } else { end };
            out.push((base + start, base + end));
        }
    }
    out.sort_unstable();
    out
}

/// Days from `from` to `to`, both inclusive, wrapping over Sunday.
fn each_day(from: u32, to: u32) -> Vec<u32> {
    let mut out = Vec::with_capacity(7);
    let mut d = from;
    loop {
        out.push(d);
        if d == to || out.len() == 7 {
            break;
        }
        d = (d + 1) % 7;
    }
    out
}

fn compact(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace()).collect()
}

#[derive(Debug, Clone)]
enum Selector {
    PublicHoliday,
    Items(Vec<Item>),
}

#[derive(Debug, Clone)]
enum Item {
    /// Weekday range, Monday = 0.
    Weekday(u32, u32),
    /// Calendar-date range, `(month, day)` each.
    Date((u32, u32), (u32, u32)),
}

fn parse_selector(s: &str) -> Option<Selector> {
    let s = s.trim();
    if s.is_empty() {
        return None;
    }
    let mut items = Vec::new();
    let mut holiday = false;
    for part in s.split(',') {
        let part = part.trim();
        if part.is_empty() {
            return None;
        }
        if part.eq_ignore_ascii_case("ph") {
            holiday = true;
            continue;
        }
        items.push(parse_item(part)?);
    }
    match (items.is_empty(), holiday) {
        (true, true) => Some(Selector::PublicHoliday),
        (true, false) => None,
        // `Mo-Fr,PH`: the PH part is dropped, the weekdays stand.
        (false, _) => Some(Selector::Items(items)),
    }
}

fn parse_item(part: &str) -> Option<Item> {
    let part = part.to_ascii_lowercase();
    let (first, last) = match part.split_once('-') {
        Some((a, b)) => (a, Some(b)),
        None => (part.as_str(), None),
    };
    if let Some(from) = weekday(first) {
        let to = match last {
            None => from,
            Some(b) => weekday(b)?,
        };
        return Some(Item::Weekday(from, to));
    }
    let start = month_day(first)?;
    let end = match last {
        None => start,
        Some(b) => match month_day(b) {
            Some(md) => md,
            // `Dec 24-26`: a day of the same month.
            None => {
                let day: u32 = b.parse().ok()?;
                if !(1..=31).contains(&day) {
                    return None;
                }
                (start.0, day)
            }
        },
    };
    Some(Item::Date(start, end))
}

fn weekday(s: &str) -> Option<u32> {
    Some(match s {
        "mo" => 0,
        "tu" => 1,
        "we" => 2,
        "th" => 3,
        "fr" => 4,
        "sa" => 5,
        "su" => 6,
        _ => return None,
    })
}

fn month_day(s: &str) -> Option<(u32, u32)> {
    const MONTHS: [&str; 12] = [
        "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
    ];
    let (idx, prefix) = MONTHS.iter().enumerate().find(|(_, m)| s.starts_with(*m))?;
    let rest = &s[prefix.len()..];
    // `sept` is common in OSM data.
    let rest = rest.strip_prefix('t').unwrap_or(rest);
    let day: u32 = rest.parse().ok()?;
    if !(1..=31).contains(&day) {
        return None;
    }
    Some((idx as u32 + 1, day))
}

#[derive(Debug, Clone)]
enum Value {
    /// Nothing after the selector.
    Empty,
    Off,
    Times(Vec<(u32, u32)>),
}

fn parse_value(s: &str) -> Option<Value> {
    let s = s.trim();
    if s.is_empty() {
        return Some(Value::Empty);
    }
    if s.eq_ignore_ascii_case("off") || s.eq_ignore_ascii_case("closed") {
        return Some(Value::Off);
    }
    let mut spans = Vec::new();
    for part in s.split(',') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        let (from, to) = part.split_once('-')?;
        let from = parse_time(from)?;
        let to = parse_time(to)?;
        if from == to {
            continue;
        }
        spans.push((from, to));
    }
    if spans.is_empty() {
        None
    } else {
        Some(Value::Times(spans))
    }
}

fn parse_time(s: &str) -> Option<u32> {
    let (hours, minutes) = s.trim().split_once(':')?;
    let hours: u32 = hours.trim().parse().ok()?;
    let minutes: u32 = minutes.trim().parse().ok()?;
    // 24:00 is the end of the day; 26:00 is 02:00 tomorrow.
    if hours > 48 || minutes > 59 {
        return None;
    }
    Some(hours * 60 + minutes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    fn at(y: i32, m: u32, d: u32, hh: u32, mm: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(y, m, d)
            .unwrap()
            .and_hms_opt(hh, mm, 0)
            .unwrap()
    }

    /// 2026-06-15 is a Monday.
    fn monday(hh: u32, mm: u32) -> NaiveDateTime {
        at(2026, 6, 15, hh, mm)
    }

    #[test]
    fn the_fixture_dates_are_what_they_claim() {
        assert_eq!(monday(0, 0).date().weekday().num_days_from_monday(), 0);
        assert_eq!(
            at(2026, 6, 19, 0, 0)
                .date()
                .weekday()
                .num_days_from_monday(),
            4
        );
        assert_eq!(
            at(2026, 6, 20, 0, 0)
                .date()
                .weekday()
                .num_days_from_monday(),
            5
        );
        assert_eq!(
            at(2026, 6, 21, 0, 0)
                .date()
                .weekday()
                .num_days_from_monday(),
            6
        );
    }

    #[test]
    fn always_open() {
        assert_eq!(is_open("24/7", monday(3, 0)), Some(true));
        assert_eq!(is_open("24/7", at(2026, 12, 27, 23, 59)), Some(true));
        assert_eq!(is_open("24/7; PH off", monday(12, 0)), Some(true));
        assert_eq!(is_open("24/7 ; PH off", monday(12, 0)), Some(true));
        assert_eq!(is_open("24 / 7", monday(12, 0)), Some(true));
    }

    #[test]
    fn weekday_range() {
        let spec = "Mo-Fr 09:00-18:00";
        assert_eq!(is_open(spec, monday(9, 0)), Some(true));
        assert_eq!(is_open(spec, monday(12, 30)), Some(true));
        assert_eq!(is_open(spec, monday(17, 59)), Some(true));
        assert_eq!(is_open(spec, monday(8, 59)), Some(false));
        assert_eq!(is_open(spec, monday(18, 0)), Some(false));
        // Saturday and Sunday are not mentioned: closed, not unknown.
        assert_eq!(is_open(spec, at(2026, 6, 20, 12, 0)), Some(false));
        assert_eq!(is_open(spec, at(2026, 6, 21, 12, 0)), Some(false));
    }

    #[test]
    fn day_list_and_lunch_break() {
        let spec = "Mo,We,Fr 09:00-12:00,13:00-18:00";
        assert_eq!(is_open(spec, monday(11, 0)), Some(true));
        assert_eq!(is_open(spec, monday(12, 30)), Some(false));
        assert_eq!(is_open(spec, monday(13, 0)), Some(true));
        // Tuesday is not selected: no opinion, so closed.
        assert_eq!(is_open(spec, at(2026, 6, 16, 10, 0)), Some(false));
        assert_eq!(is_open(spec, at(2026, 6, 17, 10, 0)), Some(true));
    }

    #[test]
    fn full_week_with_sunday_off() {
        let spec = "Mo-Fr 09:00-17:00; Sa 09:00-13:00; Su off";
        assert_eq!(is_open(spec, monday(16, 0)), Some(true));
        assert_eq!(is_open(spec, at(2026, 6, 20, 10, 0)), Some(true));
        assert_eq!(is_open(spec, at(2026, 6, 20, 14, 0)), Some(false));
        assert_eq!(is_open(spec, at(2026, 6, 21, 10, 0)), Some(false));
    }

    #[test]
    fn past_midnight() {
        let spec = "Fr,Sa 18:00-02:00";
        // Friday evening (2026-06-19 is a Friday).
        assert_eq!(is_open(spec, at(2026, 6, 19, 23, 0)), Some(true));
        // Saturday 01:00 is the tail of Friday's interval.
        assert_eq!(is_open(spec, at(2026, 6, 20, 1, 0)), Some(true));
        assert_eq!(is_open(spec, at(2026, 6, 20, 2, 0)), Some(false));
        assert_eq!(is_open(spec, at(2026, 6, 20, 23, 0)), Some(true));
        // Sunday 01:00 is the tail of Saturday's.
        assert_eq!(is_open(spec, at(2026, 6, 21, 1, 0)), Some(true));
        assert_eq!(is_open(spec, at(2026, 6, 22, 1, 0)), Some(false));
        assert_eq!(is_open(spec, at(2026, 6, 18, 23, 0)), Some(false));
    }

    #[test]
    fn past_midnight_written_as_26_hours() {
        let spec = "Sa 20:00-26:00";
        assert_eq!(is_open(spec, at(2026, 6, 20, 23, 0)), Some(true));
        assert_eq!(is_open(spec, at(2026, 6, 21, 1, 30)), Some(true));
        assert_eq!(is_open(spec, at(2026, 6, 21, 2, 0)), Some(false));
    }

    #[test]
    fn wrapping_day_range() {
        let spec = "Sa-Mo 22:00-02:00";
        assert_eq!(is_open(spec, at(2026, 6, 20, 23, 0)), Some(true));
        assert_eq!(is_open(spec, at(2026, 6, 21, 23, 0)), Some(true));
        assert_eq!(is_open(spec, monday(23, 0)), Some(true));
        // And their tails — including Monday's, which runs into Tuesday.
        assert_eq!(is_open(spec, at(2026, 6, 21, 1, 0)), Some(true));
        assert_eq!(is_open(spec, at(2026, 6, 16, 1, 0)), Some(true));
        assert_eq!(is_open(spec, at(2026, 6, 16, 3, 0)), Some(false));
        // Friday is outside the range entirely.
        assert_eq!(is_open(spec, at(2026, 6, 19, 23, 0)), Some(false));
    }

    #[test]
    fn no_day_selector_means_every_day() {
        let spec = "10:00-16:00";
        assert_eq!(is_open(spec, monday(12, 0)), Some(true));
        assert_eq!(is_open(spec, at(2026, 6, 21, 12, 0)), Some(true));
        assert_eq!(is_open(spec, monday(9, 0)), Some(false));
    }

    #[test]
    fn all_day_forms() {
        assert_eq!(is_open("Mo-Su 00:00-24:00", monday(0, 0)), Some(true));
        assert_eq!(is_open("Mo-Su 00:00-24:00", monday(23, 59)), Some(true));
        // A weekday selector with no time means all day.
        assert_eq!(is_open("Mo-Sa", monday(5, 0)), Some(true));
        assert_eq!(is_open("Mo-Sa", at(2026, 6, 21, 5, 0)), Some(false));
    }

    #[test]
    fn calendar_date_override() {
        let spec = "Mo-Fr 09:00-17:00; Dec 25 off";
        assert_eq!(is_open(spec, at(2026, 12, 25, 12, 0)), Some(false));
        assert_eq!(is_open(spec, at(2026, 12, 24, 12, 0)), Some(true));
        let spec = "Dec 25 10:00-14:00";
        assert_eq!(is_open(spec, at(2026, 12, 25, 12, 0)), Some(true));
        assert_eq!(is_open(spec, at(2026, 12, 25, 15, 0)), Some(false));
        assert_eq!(is_open(spec, at(2026, 12, 26, 12, 0)), Some(false));
        // A range over New Year.
        let spec = "24/7; Dec 25-Jan 01 off";
        assert_eq!(is_open(spec, at(2026, 12, 31, 12, 0)), Some(false));
        assert_eq!(is_open(spec, at(2027, 1, 1, 12, 0)), Some(false));
        assert_eq!(is_open(spec, at(2027, 1, 2, 12, 0)), Some(true));
    }

    #[test]
    fn date_range_same_month() {
        let spec = "24/7; Dec 24-26 off";
        assert_eq!(is_open(spec, at(2026, 12, 25, 12, 0)), Some(false));
        assert_eq!(is_open(spec, at(2026, 12, 27, 12, 0)), Some(true));
    }

    #[test]
    fn later_rule_wins() {
        // The date override comes last, so it wins on the day it names.
        assert_eq!(
            is_open("Dec 25 off; Mo-Fr 09:00-17:00", at(2026, 12, 25, 12, 0)),
            Some(true)
        );
    }

    #[test]
    fn comments_are_ignored() {
        assert_eq!(
            is_open("Mo-Fr 09:00-17:00 \"by appointment\"", monday(10, 0)),
            Some(true)
        );
        assert_eq!(is_open("\"closed for now\"", monday(10, 0)), None);
    }

    #[test]
    fn unknown_is_none() {
        for spec in [
            "",
            "   ",
            "sunrise-sunset",
            "Mo-Fr sunrise-sunset",
            "09:00+",
            "Mo-Fr 09:00-17:00; week 1-5/2",
            "by appointment",
            "Mo-Fr 09",
            "Mo-Fr 09:00-17:00 extra",
            "Jun-Aug",
            "easter",
            "PH off",
        ] {
            assert_eq!(is_open(spec, monday(10, 0)), None, "spec {spec:?}");
        }
    }

    #[test]
    fn public_holiday_does_not_participate() {
        assert_eq!(
            is_open("Mo-Fr 09:00-17:00; PH off", monday(10, 0)),
            Some(true)
        );
        assert_eq!(
            is_open("Mo-Fr 09:00-17:00; PH off", at(2026, 6, 20, 10, 0)),
            Some(false)
        );
        // `Mo-Fr,PH`: the PH selector is dropped, the weekdays stand.
        assert_eq!(is_open("Mo-Fr,PH 09:00-17:00", monday(10, 0)), Some(true));
    }

    #[test]
    fn closed_keyword_and_off() {
        assert_eq!(is_open("off", monday(10, 0)), Some(false));
        assert_eq!(
            is_open("Su off; Mo-Sa 08:00-20:00", monday(10, 0)),
            Some(true)
        );
        assert_eq!(
            is_open("Su closed; Mo-Sa 08:00-20:00", at(2026, 6, 21, 10, 0)),
            Some(false)
        );
    }

    #[test]
    fn fallback_rule_keeps_the_readable_part() {
        assert_eq!(
            is_open("Mo-Fr 09:00-17:00 || \"call ahead\"", monday(10, 0)),
            Some(true)
        );
    }

    #[test]
    fn parses_reports_what_it_can_read() {
        assert!(parses("Mo-Fr 09:00-17:00"));
        assert!(parses("24/7"));
        assert!(!parses("sunrise-sunset"));
        assert!(!parses(""));
    }

    #[test]
    fn intervals_and_days_helpers() {
        assert_eq!(each_day(5, 1), vec![5, 6, 0, 1]);
        assert_eq!(each_day(0, 0), vec![0]);
        assert!(in_span(600, 1020, 600));
        assert!(!in_span(600, 1020, 1020));
        assert!(overlaps(600, 1020, 0, 1440));
        assert!(!overlaps(600, 1020, 1020, 1300));
        assert!(in_range((12, 25), (12, 25), (1, 1)));
        assert!(in_range((12, 31), (12, 25), (1, 1)));
        assert!(!in_range((12, 24), (12, 25), (1, 1)));
    }
}
