//! Task buckets (spec section 5.1): path rules and the pure pieces of bucket files.
//!
//! A bucket is a Markdown file under `tasks/`; the root bucket is `tasks.md`. Everything here is a
//! pure function of text. Walking the folder is keel-fs's job.

use crate::checkbox::parse_checkbox;
use crate::text::{is_continuation, split_lines};

const MAX_SEGMENTS: usize = 32;
const MAX_SEGMENT_CHARS: usize = 80;
const RESERVED: [&str; 4] = ["CON", "PRN", "AUX", "NUL"];

/// Parse a bucket path typed or sent by the screen. "" or whitespace = the root bucket (empty Vec).
pub fn parse_bucket(path: &str) -> Result<Vec<String>, String> {
    if path.trim().is_empty() {
        return Ok(Vec::new());
    }
    let segments: Vec<&str> = path.split('/').map(str::trim).collect();
    if segments.len() > MAX_SEGMENTS {
        return Err(format!(
            "A bucket can't be nested more than {MAX_SEGMENTS} levels."
        ));
    }
    segments.into_iter().map(segment).collect()
}

fn segment(s: &str) -> Result<String, String> {
    if s.is_empty() {
        return Err("A bucket name can't be empty.".into());
    }
    if s.is_empty() || s == "." || s == ".." {
        return Err("A bucket name can't be a dot.".into());
    }
    if s.chars().any(|c| "<>:\"\\|?*".contains(c) || c < '\u{20}') {
        return Err("A bucket name can't contain < > : \" \\ | ? *".into());
    }
    if s.ends_with('.') {
        return Err("A bucket name can't end with a dot.".into());
    }
    if s.chars().count() > MAX_SEGMENT_CHARS {
        return Err(format!(
            "A bucket name can't be longer than {MAX_SEGMENT_CHARS} characters."
        ));
    }
    let stem = s.split('.').next().unwrap_or(s).to_ascii_uppercase();
    let numbered = |p: &str| {
        stem.strip_prefix(p)
            .is_some_and(|n| matches!(n.as_bytes(), [b'1'..=b'9']))
    };
    if RESERVED.contains(&stem.as_str()) || numbered("COM") || numbered("LPT") {
        return Err(format!("{s} is a name Windows reserves."));
    }
    Ok(s.to_string())
}

/// The bucket a linked folder gets: the folder's own name made valid, then " 2", " 3" while taken.
pub fn folder_bucket_name(folder: &str, taken: impl Fn(&str) -> bool) -> String {
    let kept: String = folder
        .chars()
        .filter(|&c| !"<>:\"/\\|?*".contains(c) && c >= ' ')
        .take(MAX_SEGMENT_CHARS - 4)
        .collect();
    let kept = kept.trim().trim_end_matches('.').trim_end();
    // Still refused with a number after it (empty, or "con.txt"): the name is no use at all.
    let base = if kept.is_empty() || segment(&format!("{kept} 2")).is_err() {
        "Project"
    } else {
        kept
    };
    std::iter::once(base.to_string())
        .chain((2..).map(|n| format!("{base} {n}")))
        .find(|n| segment(n).is_ok() && !n.eq_ignore_ascii_case("tasks") && !taken(n))
        .expect("there is always a free number")
}

/// Relative file of a bucket: [] -> "tasks.md"; ["School","Math"] -> "tasks/School/Math.md".
pub fn bucket_file(segments: &[String]) -> String {
    if segments.is_empty() {
        "tasks.md".to_string()
    } else {
        format!("tasks/{}.md", segments.join("/"))
    }
}

/// The first content of a new bucket file: "# <last segment>\n" ("# Tasks\n" for the root).
pub fn new_bucket_file(segments: &[String]) -> String {
    format!("# {}\n", segments.last().map_or("Tasks", String::as_str))
}

/// True when the text holds nothing but headings, blank lines and task entries (task lines with
/// their steps/continuation lines): such a bucket can be deleted after its tasks are moved.
pub fn only_tasks(text: &str) -> bool {
    let mut in_task = false;
    for line in &split_lines(text).lines {
        let t = line.text.as_str();
        if parse_checkbox(t).is_some_and(|b| b.is_top_level()) {
            in_task = true;
        } else if t.trim().is_empty() {
            in_task = false;
        } else if in_task && is_continuation(t) {
            // a step or wrapped text of the task above
        } else if t.starts_with('#') {
            in_task = false;
        } else {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn segs(path: &str) -> Vec<String> {
        parse_bucket(path).unwrap()
    }

    #[test]
    fn root_is_empty() {
        assert!(segs("").is_empty());
        assert!(segs("   ").is_empty());
    }

    #[test]
    fn splits_and_trims_segments() {
        assert_eq!(segs("School/Math"), ["School", "Math"]);
        assert_eq!(segs(" School / Math "), ["School", "Math"]);
        assert_eq!(segs("Café 2"), ["Café 2"]);
    }

    #[test]
    fn rejects_empty_segments() {
        for p in ["a//b", "/a", "a/", "a/ /b"] {
            assert_eq!(
                parse_bucket(p),
                Err("A bucket name can't be empty.".to_string()),
                "{p}"
            );
        }
    }

    #[test]
    fn rejects_dot_segments_and_trailing_dots() {
        for p in [".", "..", "a/..", "a/./b", "name.", "a/b..", "x. /y"] {
            assert!(parse_bucket(p).is_err(), "{p}");
        }
        assert!(parse_bucket("v1.2").is_ok());
        assert!(parse_bucket(".hidden").is_ok());
    }

    #[test]
    fn rejects_forbidden_characters() {
        for c in [
            '<', '>', ':', '"', '\\', '|', '?', '*', '\u{1f}', '\n', '\t',
        ] {
            let p = format!("a{c}b");
            assert_eq!(
                parse_bucket(&p),
                Err("A bucket name can't contain < > : \" \\ | ? *".to_string()),
                "{c:?}"
            );
        }
    }

    #[test]
    fn rejects_reserved_windows_names() {
        for p in [
            "con", "PRN", "Aux", "nul", "COM1", "com9", "LPT1", "lpt9", "nul.txt", "a/CON.x",
        ] {
            assert!(parse_bucket(p).is_err(), "{p}");
        }
        for p in ["COM0", "COM10", "console", "LPT", "a.con"] {
            assert!(parse_bucket(p).is_ok(), "{p}");
        }
    }

    #[test]
    fn rejects_long_names_and_deep_paths() {
        assert!(parse_bucket(&"a".repeat(80)).is_ok());
        assert!(parse_bucket(&"a".repeat(81)).is_err());
        assert!(parse_bucket(&vec!["a"; 32].join("/")).is_ok());
        assert!(parse_bucket(&vec!["a"; 33].join("/")).is_err());
    }

    #[test]
    fn a_folder_names_its_bucket() {
        let free = |f: &str| folder_bucket_name(f, |_| false);
        assert_eq!(free("site"), "site");
        assert_eq!(free(" a:b?. "), "ab");
        assert_eq!(free("tasks"), "tasks 2");
        assert_eq!(free("CON"), "CON 2");
        assert_eq!(free("con.x"), "Project");
        assert_eq!(free(""), "Project");
        assert!(parse_bucket(&free(&"a".repeat(200))).is_ok());
        assert_eq!(
            folder_bucket_name("Site", |n| ["Site", "Site 2"].contains(&n)),
            "Site 3"
        );
    }

    #[test]
    fn bucket_file_paths() {
        assert_eq!(bucket_file(&[]), "tasks.md");
        assert_eq!(bucket_file(&segs("School")), "tasks/School.md");
        assert_eq!(bucket_file(&segs("A/B/C")), "tasks/A/B/C.md");
    }

    #[test]
    fn new_file_is_a_heading() {
        assert_eq!(new_bucket_file(&[]), "# Tasks\n");
        assert_eq!(new_bucket_file(&segs("School/Math")), "# Math\n");
    }

    #[test]
    fn only_tasks_accepts_headings_blanks_and_entries() {
        assert!(only_tasks(""));
        assert!(only_tasks("# Math\n"));
        assert!(only_tasks(
            "# Math\n\n## Week 1\n- [ ] a\n    - [x] step\n  wrapped text\n\n- [x] b\n"
        ));
        assert!(only_tasks("# Math\r\n- [ ] a\r\n"));
    }

    #[test]
    fn only_tasks_rejects_everything_else() {
        assert!(!only_tasks("# Math\nSome notes\n- [ ] a\n"));
        assert!(!only_tasks("# Math\n- plain item\n"));
        assert!(!only_tasks("- [ ] a\n> quote\n"));
        assert!(!only_tasks("# Math\n    indented prose\n"));
        assert!(!only_tasks("- [ ] a\n\n    orphaned after blank\n"));
    }
}
