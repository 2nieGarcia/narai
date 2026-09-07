/**
 * The write path. See section 9 of spec/FORMAT.md.
 *
 * Every function here takes the file's current text and returns new text. Nothing is serialised
 * from a model: we locate the one line that must change and splice it, so unknown frontmatter,
 * unknown headings, prose, indentation, line endings and the trailing-newline convention all
 * survive untouched.
 *
 * These functions are pure. Reading the file, re-checking it has not changed underneath us, and
 * replacing it atomically are the filesystem layer's job, not this module's.
 */

import { splitLines, joinLines, replaceLine, insertLines } from './text.js';
import type { Doc } from './text.js';
import { setCheckboxDone, parseCheckbox, isTopLevel } from './checkbox.js';
import { findSection, entriesIn, splitNote } from './daily.js';
import type { Section } from './daily.js';
import { normaliseKey } from './habit.js';
import { formatTaskLine } from './tasks.js';
import type { DueFormat } from './tasks.js';
import type { IsoDate } from './dates.js';

export interface EditResult {
  readonly text: string;
  /** False when the requested change was already true, so callers can skip the write entirely. */
  readonly changed: boolean;
}

const unchanged = (text: string): EditResult => ({ text, changed: false });

/**
 * The primitive every completion edit goes through: set one checkbox's state and touch nothing
 * else. A line that is not a checkbox is left exactly as it is.
 */
export function setLineDone(text: string, lineIndex: number, done: boolean): EditResult {
  const doc = splitLines(text);
  const line = doc.lines[lineIndex];
  if (line === undefined) return unchanged(text);

  const next = setCheckboxDone(line.text, done);
  if (next === line.text) return unchanged(text);

  return { text: joinLines(replaceLine(doc, lineIndex, next)), changed: true };
}

export const setTaskDone = setLineDone;

/**
 * Tick or untick a habit in a daily file, adding the line (and the section) if needed.
 *
 * Unticking a habit that was never recorded is a no-op rather than a write: there is nothing to
 * undo, and creating a line to represent "not done" would be noise.
 */
export function setHabitDone(text: string, habitName: string, done: boolean): EditResult {
  const doc = splitLines(text);
  const key = normaliseKey(habitName);
  const section = findSection(doc, 'habits');

  for (const entry of entriesIn(doc, section)) {
    if (matchesKey(entry.rawText, key)) {
      return setLineDone(text, entry.lineIndex, done);
    }
  }

  if (!done) return unchanged(text);

  const line = '- [x] ' + habitName.trim();
  if (section === null) {
    return { text: joinLines(appendSection(doc, 'Habits', line)), changed: true };
  }
  return { text: joinLines(insertLines(doc, insertionPoint(doc, section), [line])), changed: true };
}

function matchesKey(rawText: string, key: string): boolean {
  if (normaliseKey(rawText) === key) return true;
  return normaliseKey(splitNote(rawText).name) === key;
}

/** Append a task to tasks.md, after the last existing task line. */
export function appendTask(
  text: string,
  taskText: string,
  due: IsoDate | undefined,
  format: DueFormat = 'plain',
): EditResult {
  const trimmed = taskText.trim();
  if (trimmed === '') return unchanged(text);

  const doc = splitLines(text);
  const line = formatTaskLine(trimmed, due, format);
  const index = lastTopLevelCheckbox(doc, 0, doc.lines.length);
  const at = index === -1 ? doc.lines.length : endOfEntry(doc, index, doc.lines.length);
  return { text: joinLines(insertLines(doc, at, [line])), changed: true };
}

/**
 * Where a new entry goes inside a section: after the last checkbox already there, so existing
 * order is never disturbed; otherwise immediately after the heading.
 */
function insertionPoint(doc: Doc, section: Section): number {
  const last = lastTopLevelCheckbox(doc, section.startIndex, section.endIndex);
  return last === -1 ? section.startIndex : endOfEntry(doc, last, section.endIndex);
}

function lastTopLevelCheckbox(doc: Doc, from: number, to: number): number {
  for (let i = Math.min(to, doc.lines.length) - 1; i >= from; i--) {
    const box = parseCheckbox(doc.lines[i]!.text);
    if (box !== null && isTopLevel(box)) return i;
  }
  return -1;
}

/**
 * One past the last line belonging to the entry at `index`, including any indented subtasks or
 * continuation lines. Inserting before those would tear a subtask away from its parent.
 */
function endOfEntry(doc: Doc, index: number, limit: number): number {
  let i = index + 1;
  const end = Math.min(limit, doc.lines.length);
  while (i < end && /^\s+\S/.test(doc.lines[i]!.text)) i++;
  return i;
}

/** Append a new `## <title>` section at end of file, separated by a blank line. */
function appendSection(doc: Doc, title: string, ...body: string[]): Doc {
  const needsBlank = doc.lines.length > 0 && doc.lines[doc.lines.length - 1]!.text.trim() !== '';
  const block = [...(needsBlank ? [''] : []), '## ' + title, ...body];
  return insertLines(doc, doc.lines.length, block);
}

/**
 * The initial content of a daily file, created lazily on the day's first write.
 *
 * Deliberately just a title: sections are added when they first have something in them, so we
 * never leave a trail of empty scaffolding across the vault.
 */
export function newDailyFile(date: IsoDate): string {
  return '# ' + date + '\n';
}
