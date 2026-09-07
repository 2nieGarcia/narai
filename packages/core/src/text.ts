/**
 * Line-level text primitives.
 *
 * Everything in this file exists to satisfy section 9 of spec/FORMAT.md: an edit must change the
 * line it targets and nothing else. We therefore never re-serialise a document from a model — we
 * splice individual lines and keep each line's original ending, plus any BOM, untouched.
 */

/** One line of a document, with the exact ending that followed it (may be empty at EOF). */
export interface Line {
  readonly text: string;
  readonly ending: string;
}

export interface Doc {
  /** A leading byte-order mark, or the empty string. Preserved verbatim. */
  readonly bom: string;
  readonly lines: readonly Line[];
}

const BOM = '\uFEFF';

/**
 * Split text into lines, preserving each line's own ending. Mixed CRLF/LF files round-trip
 * exactly, as do files with and without a trailing newline.
 */
export function splitLines(input: string): Doc {
  let rest = input;
  let bom = '';
  if (rest.startsWith(BOM)) {
    bom = BOM;
    rest = rest.slice(BOM.length);
  }

  const lines: Line[] = [];
  let start = 0;
  for (let i = 0; i < rest.length; i++) {
    const ch = rest[i];
    if (ch === '\n') {
      const isCrlf = i > start && rest[i - 1] === '\r';
      const textEnd = isCrlf ? i - 1 : i;
      lines.push({ text: rest.slice(start, textEnd), ending: isCrlf ? '\r\n' : '\n' });
      start = i + 1;
    }
  }
  // Trailing content with no final newline.
  if (start < rest.length) {
    lines.push({ text: rest.slice(start), ending: '' });
  }

  return { bom, lines };
}

export function joinLines(doc: Doc): string {
  let out = doc.bom;
  for (const line of doc.lines) out += line.text + line.ending;
  return out;
}

/** Replace one line's text, keeping its original ending. */
export function replaceLine(doc: Doc, index: number, text: string): Doc {
  const line = doc.lines[index];
  if (line === undefined) throw new RangeError(`no line at index ${index}`);
  const lines = doc.lines.slice();
  lines[index] = { text, ending: line.ending };
  return { bom: doc.bom, lines };
}

/**
 * Insert lines before `index` (use doc.lines.length to append). New lines adopt the document's
 * dominant ending so we never introduce a foreign line-ending style.
 */
export function insertLines(doc: Doc, index: number, texts: readonly string[]): Doc {
  if (texts.length === 0) return doc;
  const ending = dominantEnding(doc);
  const lines = doc.lines.slice();

  // Appending at EOF onto a line that has no ending: give that line one first, or the new content
  // would be glued onto it.
  if (index >= lines.length && lines.length > 0) {
    const last = lines[lines.length - 1]!;
    if (last.ending === '') lines[lines.length - 1] = { text: last.text, ending };
  }

  const inserted: Line[] = texts.map((text) => ({ text, ending }));

  // Preserve "no trailing newline" as a file property: if the document did not end with a newline,
  // the new final line should not either.
  const appendingAtEof = index >= lines.length;
  const hadNoTrailingNewline = doc.lines.length > 0 && doc.lines[doc.lines.length - 1]!.ending === '';
  if (appendingAtEof && hadNoTrailingNewline) {
    inserted[inserted.length - 1] = { text: inserted[inserted.length - 1]!.text, ending: '' };
  }

  lines.splice(Math.min(index, lines.length), 0, ...inserted);
  return { bom: doc.bom, lines };
}

/** The line ending used by most of the document; LF when there is nothing to go on. */
export function dominantEnding(doc: Doc): string {
  let crlf = 0;
  let lf = 0;
  for (const line of doc.lines) {
    if (line.ending === '\r\n') crlf++;
    else if (line.ending === '\n') lf++;
  }
  return crlf > lf ? '\r\n' : '\n';
}
