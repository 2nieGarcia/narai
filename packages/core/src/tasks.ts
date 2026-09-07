/**
 * The flat task list. See section 5 of spec/FORMAT.md.
 *
 * Open and completed tasks live in the same file and completion flips the box in place. Nothing
 * here ever moves a line, because a move that syncs halfway becomes a duplicate or a deletion.
 */

import { splitLines } from './text.js';
import { parseCheckbox, isTopLevel } from './checkbox.js';
import { isIsoDate } from './dates.js';
import type { IsoDate } from './dates.js';

export type DueFormat = 'plain' | 'emoji';

export interface Task {
  /** Task text with the due-date marker removed. */
  readonly text: string;
  /** Full text as written, including the due-date marker. */
  readonly rawText: string;
  readonly done: boolean;
  readonly due?: IsoDate;
  readonly lineIndex: number;
}

const CALENDAR = '\u{1F4C5}';

// A tolerant reader accepts all three forms; a conservative writer emits one (spec section 5).
const DUE_PATTERNS: readonly RegExp[] = [
  /\s*\(due\s+(\d{4}-\d{2}-\d{2})\)/iu,
  new RegExp('\\s*' + CALENDAR + '\\s*(\\d{4}-\\d{2}-\\d{2})', 'u'),
  /\s*\[due::\s*(\d{4}-\d{2}-\d{2})\]/iu,
];

export function extractDue(rawText: string): { text: string; due?: IsoDate } {
  for (const pattern of DUE_PATTERNS) {
    const m = pattern.exec(rawText);
    if (m === null) continue;
    const candidate = m[1]!;
    if (!isIsoDate(candidate)) continue;
    const text = (rawText.slice(0, m.index) + rawText.slice(m.index + m[0].length)).trim();
    return { text, due: candidate };
  }
  return { text: rawText.trim() };
}

export function formatDue(due: IsoDate, format: DueFormat): string {
  return format === 'emoji' ? CALENDAR + ' ' + due : '(due ' + due + ')';
}

/** Render a full task line. Used when appending; never used to rewrite an existing line. */
export function formatTaskLine(text: string, due: IsoDate | undefined, format: DueFormat): string {
  const suffix = due === undefined ? '' : ' ' + formatDue(due, format);
  return '- [ ] ' + text.trim() + suffix;
}

/**
 * Every top-level checkbox in the file is a task. There is no required heading, so a user can
 * organise tasks.md with their own headings without the parser losing track.
 */
export function parseTasks(text: string): Task[] {
  const doc = splitLines(text);
  const out: Task[] = [];
  for (let i = 0; i < doc.lines.length; i++) {
    const box = parseCheckbox(doc.lines[i]!.text);
    if (box === null || !isTopLevel(box)) continue;
    const rawText = box.text.trim();
    const { text: clean, due } = extractDue(rawText);
    out.push({
      text: clean,
      rawText,
      done: box.done,
      ...(due !== undefined ? { due } : {}),
      lineIndex: i,
    });
  }
  return out;
}
