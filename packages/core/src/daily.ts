/**
 * Daily files. See section 4 of spec/FORMAT.md.
 *
 * The daily file is the canonical record of what happened on one day. Everything here is read-only
 * analysis; edits live in edits.ts.
 */

import { splitLines } from './text.js';
import type { Doc } from './text.js';
import { parseCheckbox, isTopLevel } from './checkbox.js';
import type { IsoDate } from './dates.js';

export type SectionName = 'habits' | 'tasks' | 'notes';

export interface Section {
  readonly headingIndex: number;
  readonly level: number;
  /** First line of content, i.e. headingIndex + 1. */
  readonly startIndex: number;
  /** One past the last line of content. */
  readonly endIndex: number;
}

/** A checkbox entry found in a daily file, with the line it came from. */
export interface Entry {
  /** Full text after the checkbox, before any note is split off. */
  readonly rawText: string;
  readonly done: boolean;
  readonly lineIndex: number;
}

export interface DailyLog {
  readonly date: IsoDate;
  readonly habits: readonly Entry[];
  readonly tasks: readonly Entry[];
  readonly notes: string;
}

const HEADING_RE = /^(#{1,6})\s+(.*?)\s*$/;

/**
 * Locate a named section by heading text, case-insensitively, at any heading level. The section
 * runs until the next heading of the same or shallower level, so subheadings nest correctly.
 */
export function findSection(doc: Doc, name: SectionName): Section | null {
  for (let i = 0; i < doc.lines.length; i++) {
    const m = HEADING_RE.exec(doc.lines[i]!.text);
    if (m === null) continue;
    if (m[2]!.toLowerCase() !== name) continue;

    const level = m[1]!.length;
    let end = doc.lines.length;
    for (let j = i + 1; j < doc.lines.length; j++) {
      const next = HEADING_RE.exec(doc.lines[j]!.text);
      if (next !== null && next[1]!.length <= level) {
        end = j;
        break;
      }
    }
    return { headingIndex: i, level, startIndex: i + 1, endIndex: end };
  }
  return null;
}

/** Top-level checkbox entries within a section. Nested checkboxes are preserved but ignored. */
export function entriesIn(doc: Doc, section: Section | null): Entry[] {
  if (section === null) return [];
  const out: Entry[] = [];
  for (let i = section.startIndex; i < section.endIndex; i++) {
    const box = parseCheckbox(doc.lines[i]!.text);
    if (box === null || !isTopLevel(box)) continue;
    out.push({ rawText: box.text.trim(), done: box.done, lineIndex: i });
  }
  return out;
}

export function parseDaily(text: string, date: IsoDate): DailyLog {
  const doc = splitLines(text);
  const notesSection = findSection(doc, 'notes');

  return {
    date,
    habits: entriesIn(doc, findSection(doc, 'habits')),
    tasks: entriesIn(doc, findSection(doc, 'tasks')),
    notes: notesSection === null ? '' : sliceText(doc, notesSection),
  };
}

function sliceText(doc: Doc, section: Section): string {
  return doc.lines
    .slice(section.startIndex, section.endIndex)
    .map((line) => line.text)
    .join('\n')
    .trim();
}

/**
 * Split an entry into its habit name and an optional free-text note.
 *
 * Callers should try matching the full text first and only fall back to the split form, so a habit
 * whose own name contains a dash or colon still resolves (spec section 7).
 */
export function splitNote(rawText: string): { name: string; note?: string } {
  const dash = /^(.*?)\s+(?:—|–|-{1,2})\s+(.*)$/.exec(rawText);
  if (dash !== null && dash[1]!.trim() !== '') {
    return { name: dash[1]!.trim(), note: dash[2]!.trim() };
  }
  const colon = /^([^:]+):\s+(.*)$/.exec(rawText);
  if (colon !== null && colon[1]!.trim() !== '') {
    return { name: colon[1]!.trim(), note: colon[2]!.trim() };
  }
  return { name: rawText.trim() };
}
