//! Line-level text primitives.
//!
//! Everything in this file exists to satisfy section 9 of spec/FORMAT.md: an edit must change the
//! line it targets and nothing else. We therefore never re-serialise a document from a model. We
//! splice individual lines and keep each line's original ending, plus any BOM, untouched.

/// One line of a document, with the exact ending that followed it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub text: String,
    /// `"\n"`, `"\r\n"`, or `""` for a final line with no newline.
    pub ending: &'static str,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Doc {
    /// Whether the text started with a byte-order mark. Preserved verbatim.
    pub bom: bool,
    pub lines: Vec<Line>,
}

const BOM: char = '\u{FEFF}';

/// Split text into lines, preserving each line's own ending. Mixed CRLF/LF files round-trip
/// exactly, as do files with and without a trailing newline. A lone `\r` stays inside its line.
pub fn split_lines(input: &str) -> Doc {
    let (bom, rest) = match input.strip_prefix(BOM) {
        Some(rest) => (true, rest),
        None => (false, input),
    };
    let mut lines = Vec::new();
    let mut start = 0;
    // Byte offsets are safe here: `\n` and `\r` never occur inside a multi-byte UTF-8 sequence.
    for (i, byte) in rest.bytes().enumerate() {
        if byte != b'\n' {
            continue;
        }
        let crlf = i > start && rest.as_bytes()[i - 1] == b'\r';
        let end = if crlf { i - 1 } else { i };
        let ending = if crlf { "\r\n" } else { "\n" };
        lines.push(Line {
            text: rest[start..end].to_string(),
            ending,
        });
        start = i + 1;
    }
    // Trailing content with no final newline.
    if start < rest.len() {
        lines.push(Line {
            text: rest[start..].to_string(),
            ending: "",
        });
    }
    Doc { bom, lines }
}

pub fn join_lines(doc: &Doc) -> String {
    let mut out = String::new();
    if doc.bom {
        out.push(BOM);
    }
    for line in &doc.lines {
        out.push_str(&line.text);
        out.push_str(line.ending);
    }
    out
}

/// Insert lines before `index` (use `doc.lines.len()` to append). New lines adopt the document's
/// dominant ending so we never introduce a foreign line-ending style.
pub fn insert_lines(doc: &mut Doc, index: usize, texts: &[String]) {
    if texts.is_empty() {
        return;
    }
    let ending = dominant_ending(doc);
    let appending_at_eof = index >= doc.lines.len();
    let had_no_trailing_newline = doc.lines.last().is_some_and(|l| l.ending.is_empty());

    // Appending at EOF onto a line that has no ending: give that line one first, or the new
    // content would be glued onto it.
    if appending_at_eof
        && let Some(last) = doc.lines.last_mut()
        && last.ending.is_empty()
    {
        // A final `\r` is a CRLF cut short (an interrupted sync). Finishing it with `\n` keeps
        // every byte; adding a whole ending would leave a stray `\r` inside the line.
        match last.text.strip_suffix('\r') {
            Some(text) => {
                last.text = text.to_string();
                last.ending = "\r\n";
            }
            None => last.ending = ending,
        }
    }

    let mut inserted: Vec<Line> = texts
        .iter()
        .map(|t| Line {
            text: t.clone(),
            ending,
        })
        .collect();
    // Preserve "no trailing newline" as a file property: if the document did not end with a
    // newline, the new final line should not either.
    if appending_at_eof
        && had_no_trailing_newline
        && let Some(last) = inserted.last_mut()
    {
        last.ending = "";
    }
    let at = index.min(doc.lines.len());
    doc.lines.splice(at..at, inserted);
}

/// The line ending used by most of the document; LF when there is nothing to go on.
fn dominant_ending(doc: &Doc) -> &'static str {
    let crlf = doc.lines.iter().filter(|l| l.ending == "\r\n").count();
    let lf = doc.lines.iter().filter(|l| l.ending == "\n").count();
    if crlf > lf { "\r\n" } else { "\n" }
}

/// Text that will become part of one line. A line break in it would start a new entry, possibly a
/// ticked one, so breaks become spaces.
pub(crate) fn one_line(text: &str) -> String {
    text.replace("\r\n", " ").replace(['\r', '\n'], " ")
}

/// An indented line with content: a step, or a wrapped continuation of the entry above it.
pub(crate) fn is_continuation(line: &str) -> bool {
    line.starts_with(char::is_whitespace) && !line.trim().is_empty()
}

/// Remove lines `start..end`. Every remaining line keeps its own ending, so removing the final
/// line of "a\n- [ ] x" leaves "a\n".
pub fn remove_lines(doc: &mut Doc, start: usize, end: usize) {
    let end = end.min(doc.lines.len());
    if start < end {
        doc.lines.drain(start..end);
    }
}
