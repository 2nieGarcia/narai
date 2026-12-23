//! Counters. See section 3.1 and the Counters subsection of section 4 of spec/FORMAT.md.
//!
//! A counter counts a quantity through the day (glasses of water, items made, calories). Like a
//! habit file, a counter file is cold: written when the user creates or edits the counter, never by
//! counting. The counts themselves live in the daily file's `Counters` section.

use std::sync::LazyLock;

use regex::Regex;

use crate::daily::{DailyLog, Section};
use crate::dates::{NaiveDate, parse_iso_date};
use crate::frontmatter::{Value, as_boolean, as_string, as_string_list, parse_frontmatter};
use crate::habit::normalise_key;
use crate::text::{Doc, split_lines};

/// Every amount is stored in thousandths ("milli"), so 1.5 is 1500. The format never stores a
/// fractional value in floating point: `DailyLog` derives `Eq`, and the write path round-trips
/// amounts as decimal text.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct Counter {
    /// Filename stem. Not semantically meaningful; `name` is the identity.
    pub slug: String,
    pub name: String,
    pub aliases: Vec<String>,
    pub unit: Option<String>,
    /// The amount one press adds or removes, in milli. Defaults to 1000 (one unit).
    pub step: u64,
    pub quick: Vec<u64>,
    pub target: Option<u64>,
    pub created: Option<NaiveDate>,
    pub archived: bool,
}

/// Parse a counter file. Returns `None` when the file is not a counter (missing `type: counter` or
/// `name`), which is how unrelated Markdown living in `counters/` is ignored rather than misread.
pub fn parse_counter(text: &str, slug: &str) -> Option<Counter> {
    let fm = parse_frontmatter(&split_lines(text))?;
    let field = |key: &str| fm.data.get(key);
    if !as_string(field("type"))?.eq_ignore_ascii_case("counter") {
        return None;
    }
    Some(Counter {
        slug: slug.to_string(),
        name: as_string(field("name"))?,
        aliases: as_string_list(field("aliases")),
        unit: as_string(field("unit")),
        step: positive_amount(field("step")).unwrap_or(1000),
        quick: as_string_list(field("quick"))
            .into_iter()
            .filter_map(|s| {
                let milli = parse_amount(&s)?;
                (milli > 0).then_some(milli)
            })
            .collect(),
        target: positive_amount(field("target")),
        created: as_string(field("created")).and_then(|c| parse_iso_date(&c)),
        archived: as_boolean(field("archived")),
    })
}

/// A number in the section 4 number form (`digits`, optionally `.digits`) that is positive, in
/// milli. A value that is not a positive number is treated as absent (spec section 3.1).
fn positive_amount(value: Option<&Value>) -> Option<u64> {
    let s = as_string(value)?;
    let milli = parse_amount(&s)?;
    (milli > 0).then_some(milli)
}

/// Parse an amount as milli, rounding to three decimals (half up). Only `digits` or `digits.digits`
/// after trimming are accepted: no sign, no exponent, no thousands separator.
pub fn parse_amount(s: &str) -> Option<u64> {
    let s = s.trim();
    let digits = |t: &str| !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit());
    let (whole, frac) = match s.split_once('.') {
        Some((w, f)) => (w, Some(f)),
        None => (s, None),
    };
    if !digits(whole) {
        return None;
    }
    let whole: u64 = whole.parse().ok()?;
    let milli = whole.checked_mul(1000)?;
    let Some(frac) = frac else {
        return Some(milli);
    };
    if !digits(frac) {
        return None;
    }
    let digits: Vec<u64> = frac.bytes().map(|b| (b - b'0') as u64).collect();
    let mut frac_milli = 0u64;
    for &d in digits.iter().take(3) {
        frac_milli = frac_milli * 10 + d;
    }
    for _ in digits.len()..3 {
        frac_milli *= 10;
    }
    if digits.get(3).is_some_and(|&d| d >= 5) {
        frac_milli += 1;
    }
    milli.checked_add(frac_milli)
}

/// Render milli back to the writer form: at most three decimals and no trailing zeros.
pub fn format_amount(milli: u64) -> String {
    let whole = milli / 1000;
    let frac = milli % 1000;
    if frac == 0 {
        return whole.to_string();
    }
    let frac = format!("{frac:03}").trim_end_matches('0').to_string();
    format!("{whole}.{frac}")
}

/// One count line found in a daily file, with the line it came from.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct CountLine {
    pub line_index: usize,
    pub name: String,
    pub milli: u64,
}

static COUNT_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[-*+]\s+(.+?):\s*(\d+(?:\.\d+)?)(?:\s.*)?$").unwrap());

/// The count lines in a `## Counters` section: top-level list items only (the regex anchors at the
/// start of the line), in file order. Lines that do not read as a count are preserved and ignored.
pub(crate) fn counts_in(doc: &Doc, section: Option<&Section>) -> Vec<CountLine> {
    let Some(section) = section else {
        return Vec::new();
    };
    (section.start_index..section.end_index)
        .filter_map(|i| {
            let text = &doc.lines[i].text;
            let m = COUNT_RE.captures(text)?;
            let name = m[1].trim().to_string();
            let milli = parse_amount(&m[2])?;
            Some(CountLine {
                line_index: i,
                name,
                milli,
            })
        })
        .collect()
}

/// False for a name that would itself read as a count ("Water: 2 litres"): its line in the daily
/// file could not be told from another counter's.
pub fn name_reads_back(name: &str) -> bool {
    COUNT_RE
        .captures(&format!("- {name}: 1"))
        .is_some_and(|m| m[1].trim() == name.trim())
}

/// Whether a count line's name answers to this counter: the name or any alias, trimmed and
/// case-insensitive (spec section 4).
pub fn matches(counter: &Counter, name: &str) -> bool {
    let key = normalise_key(name);
    normalise_key(&counter.name) == key || counter.aliases.iter().any(|a| normalise_key(a) == key)
}

/// The counter's count on one day: the first matching line's amount, else zero.
pub fn count_on(log: &DailyLog, counter: &Counter) -> u64 {
    log.counts
        .iter()
        .find(|c| matches(counter, &c.name))
        .map_or(0, |c| c.milli)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::daily::{SectionName, find_section};

    fn parse(s: &str) -> Option<u64> {
        parse_amount(s)
    }

    #[test]
    fn a_name_that_reads_as_a_count_is_spotted() {
        for good in [
            "Water",
            "Ratio: 16",
            "Push-ups: morning",
            "7 minute workout",
        ] {
            assert!(name_reads_back(good), "{good}");
        }
        assert!(!name_reads_back("Water: 2 litres"));
    }

    #[test]
    fn parse_amount_round_trips() {
        assert_eq!(parse("1.5"), Some(1500));
        assert_eq!(parse("2"), Some(2000));
        assert_eq!(parse("0"), Some(0));
        assert_eq!(parse("1.25"), Some(1250));
        assert_eq!(parse(" 3.141 "), Some(3141));
        assert_eq!(parse("1.2345"), Some(1235)); // rounds half up to 3 decimals
        assert_eq!(parse("1.2344"), Some(1234));
        assert_eq!(parse("0.0005"), Some(1)); // half up across the milli boundary
    }

    #[test]
    fn parse_amount_rejects_non_number_forms() {
        for bad in ["-1", "1e3", "1,000", "", "1.", ".5", "1.2.3", "1 2", "+1"] {
            assert_eq!(parse(bad), None, "should reject {bad:?}");
        }
    }

    #[test]
    fn format_amount_writes_no_trailing_zeros() {
        assert_eq!(format_amount(1500), "1.5");
        assert_eq!(format_amount(2000), "2");
        assert_eq!(format_amount(1250), "1.25");
        assert_eq!(format_amount(0), "0");
        assert_eq!(format_amount(100), "0.1");
        assert_eq!(format_amount(1), "0.001");
    }

    #[test]
    fn parse_amount_and_format_amount_round_trip() {
        for milli in [
            0, 1, 9, 10, 99, 100, 999, 1000, 1500, 2000, 1250, 12345, 100000,
        ] {
            assert_eq!(parse_amount(&format_amount(milli)), Some(milli));
        }
    }

    #[test]
    fn parse_counter_reads_a_counter_file() {
        let text = "---\ntype: counter\nname: Calories\nunit: kcal\nstep: 100\nquick: [250, 500]\ntarget: 2000\ncreated: 2026-12-04\n---\n";
        let c = parse_counter(text, "calories").unwrap();
        assert_eq!(c.slug, "calories");
        assert_eq!(c.name, "Calories");
        assert_eq!(c.unit.as_deref(), Some("kcal"));
        assert_eq!(c.step, 100000);
        assert_eq!(c.quick, vec![250000, 500000]);
        assert_eq!(c.target, Some(2000000));
        assert_eq!(c.created, Some(parse_iso_date("2026-12-04").unwrap()));
        assert!(!c.archived);
    }

    #[test]
    fn parse_counter_requires_type_and_name() {
        assert!(parse_counter("---\ntype: habit\nname: X\n---\n", "x").is_none());
        assert!(parse_counter("---\ntype: counter\n---\n", "x").is_none());
        // `type` is case-insensitive.
        assert!(parse_counter("---\ntype: Counter\nname: X\n---\n", "x").is_some());
    }

    #[test]
    fn parse_counter_ignores_non_positive_numbers_and_defaults_step() {
        let text =
            "---\ntype: counter\nname: Water\nstep: -1\ntarget: zero\nquick: [1, x, 2.5]\n---\n";
        let c = parse_counter(text, "water").unwrap();
        assert_eq!(c.step, 1000); // falls back to one unit
        assert_eq!(c.target, None);
        assert_eq!(c.quick, vec![1000, 2500]);
    }

    fn doc(text: &str) -> (Doc, Option<Section>) {
        let doc = split_lines(text);
        let section = find_section(&doc, SectionName::Counters);
        (doc, section)
    }

    #[test]
    fn counts_in_reads_numbers_with_extra_text_and_ignores_non_count_lines() {
        let (doc, section) = doc(
            "## Counters\n- Water: 6 glasses\n- Calories: 1450 kcal\n- Made: 42\nnot a count\n  - Nested: 1\n",
        );
        let counts = counts_in(&doc, section.as_ref());
        assert_eq!(
            counts,
            vec![
                CountLine {
                    line_index: 1,
                    name: "Water".into(),
                    milli: 6000
                },
                CountLine {
                    line_index: 2,
                    name: "Calories".into(),
                    milli: 1450000
                },
                CountLine {
                    line_index: 3,
                    name: "Made".into(),
                    milli: 42000
                },
            ]
        );
    }

    #[test]
    fn counts_in_keeps_the_first_of_duplicate_lines() {
        let (doc, section) = doc("## Counters\n- Water: 6\n- Water: 8\n");
        let counts = counts_in(&doc, section.as_ref());
        assert_eq!(counts.len(), 2);
        assert_eq!(counts[0].milli, 6000);
    }

    #[test]
    fn matches_name_or_alias_case_insensitively_after_trimming() {
        let c = Counter {
            slug: "water".into(),
            name: "Water".into(),
            aliases: vec!["H2O".into()],
            unit: None,
            step: 1000,
            quick: vec![],
            target: None,
            created: None,
            archived: false,
        };
        assert!(matches(&c, "water"));
        assert!(matches(&c, "  WATER "));
        assert!(matches(&c, "h2o"));
        assert!(!matches(&c, "Coffee"));
    }
}
