/**
 * The most important test in this repository.
 *
 * Section 9 of spec/FORMAT.md promises that applying a change touches the targeted line and
 * nothing else: line endings, BOM, trailing-newline convention, unknown headings, prose,
 * indentation and custom checkbox statuses all survive. These properties are what make it safe to
 * point the app at a folder the user also edits by hand and syncs across devices.
 */

import { describe, it, expect } from 'vitest';
import fc from 'fast-check';
import { splitLines, joinLines } from '../src/text.js';
import { setLineDone, setHabitDone, appendTask } from '../src/edits.js';
import { parseCheckbox } from '../src/checkbox.js';

/** Lines that look like real vault content, mixed with arbitrary Unicode noise. */
const lineText = fc
  .oneof(
    { weight: 3, arbitrary: fc.constantFrom(
      '# 2026-09-08',
      '## Habits',
      '## Tasks',
      '## Notes',
      '### A subheading the app does not understand',
      '',
      '   ',
      '- [ ] Read',
      '- [x] Read - 12 pages',
      '* [X] Exercise',
      '+ [ ] Meditate',
      '1. [ ] Numbered habit',
      '- [/] In progress',
      '- [>] Deferred',
      '    - [ ] a nested subtask',
      '> a block quote',
      '---',
      'ordinary prose with a - dash',
      '| a | table |',
    ) },
    { weight: 1, arbitrary: fc.string({ unit: 'binary', maxLength: 16 }) },
  )
  // A generated line containing a newline would become two lines, which would make "same number
  // of lines" meaningless. Round-trip below is tested separately without this restriction.
  .filter((s) => !s.includes('\n'));

const document = fc
  .tuple(
    fc.constantFrom('', '﻿'),
    fc.array(fc.tuple(lineText, fc.constantFrom('\n', '\r\n')), { minLength: 1, maxLength: 20 }),
    fc.boolean(),
  )
  .map(([bom, lines, trailingNewline]) => {
    let text = bom;
    lines.forEach(([t, e], i) => {
      const last = i === lines.length - 1;
      text += t + (last && !trailingNewline ? '' : e);
    });
    return text;
  });

describe('splitLines / joinLines', () => {
  it('round-trips any string byte-for-byte', () => {
    fc.assert(
      fc.property(fc.string({ unit: 'binary', maxLength: 200 }), (text) => {
        expect(joinLines(splitLines(text))).toBe(text);
      }),
      { numRuns: 500 },
    );
  });

  it('round-trips realistic documents byte-for-byte', () => {
    fc.assert(
      fc.property(document, (text) => {
        expect(joinLines(splitLines(text))).toBe(text);
      }),
      { numRuns: 500 },
    );
  });

  it('round-trips the pathological cases exactly', () => {
    const cases = [
      '',
      '\n',
      '\r\n',
      'no trailing newline',
      '﻿# BOM first\n',
      'mixed\r\nendings\nhere\r\n',
      'lone \r carriage return stays inline\n',
      'trailing spaces   \n',
      '\n\n\n',
    ];
    for (const text of cases) {
      expect(joinLines(splitLines(text))).toBe(text);
    }
  });
});

describe('setLineDone', () => {
  it('changes at most the targeted line, and only its status character', () => {
    fc.assert(
      fc.property(document, fc.nat(), fc.boolean(), (text, rawIndex, done) => {
        const before = splitLines(text);
        if (before.lines.length === 0) return;
        const target = rawIndex % before.lines.length;

        const result = setLineDone(text, target, done);
        const after = splitLines(result.text);

        expect(after.bom).toBe(before.bom);
        expect(after.lines.length).toBe(before.lines.length);

        for (let i = 0; i < before.lines.length; i++) {
          if (i === target) continue;
          expect(after.lines[i]).toEqual(before.lines[i]);
        }

        // The target keeps its ending, and differs only inside the brackets.
        const b = before.lines[target]!;
        const a = after.lines[target]!;
        expect(a.ending).toBe(b.ending);

        if (!result.changed) {
          expect(a.text).toBe(b.text);
          return;
        }

        const boxBefore = parseCheckbox(b.text)!;
        const boxAfter = parseCheckbox(a.text)!;
        expect(boxAfter.indent).toBe(boxBefore.indent);
        expect(boxAfter.marker).toBe(boxBefore.marker);
        expect(boxAfter.gap).toBe(boxBefore.gap);
        expect(boxAfter.pad).toBe(boxBefore.pad);
        expect(boxAfter.text).toBe(boxBefore.text);
        expect(boxAfter.done).toBe(done);
      }),
      { numRuns: 800 },
    );
  });

  it('is a no-op on lines that are not checkboxes', () => {
    const text = '# Title\nprose\n\n> quote\n';
    for (let i = 0; i < 4; i++) {
      const result = setLineDone(text, i, true);
      expect(result.changed).toBe(false);
      expect(result.text).toBe(text);
    }
  });

  it('leaves a custom status alone when asked to mark not-done', () => {
    // `/` already means "not done"; flattening it to a space would destroy the user's intent.
    const text = '- [/] Half finished\n';
    expect(setLineDone(text, 0, false)).toEqual({ text, changed: false });
    expect(setLineDone(text, 0, true).text).toBe('- [x] Half finished\n');
  });
});

describe('whole-document edits', () => {
  it('setHabitDone never disturbs an unrelated line', () => {
    fc.assert(
      fc.property(document, fc.boolean(), (text, done) => {
        const before = splitLines(text);
        const result = setHabitDone(text, 'Read', done);
        const after = splitLines(result.text);

        expect(after.bom).toBe(before.bom);
        if (!result.changed) {
          expect(result.text).toBe(text);
          return;
        }

        // Only insertions or a single in-place toggle are permitted.
        expect(after.lines.length).toBeGreaterThanOrEqual(before.lines.length);
        const originals = before.lines.map((l) => l.text);
        const survivors = after.lines.map((l) => l.text);
        const differences = countMissing(originals, survivors);
        // At most one original line may have changed (the toggled checkbox).
        expect(differences).toBeLessThanOrEqual(1);
      }),
      { numRuns: 500 },
    );
  });

  it('appendTask preserves every existing line', () => {
    fc.assert(
      fc.property(document, (text) => {
        const before = splitLines(text);
        const result = appendTask(text, 'A new task', undefined, 'plain');
        const after = splitLines(result.text);

        expect(after.bom).toBe(before.bom);
        expect(countMissing(before.lines.map((l) => l.text), after.lines.map((l) => l.text))).toBe(0);
      }),
      { numRuns: 400 },
    );
  });
});

/** How many entries of `originals` are not present in `survivors`, respecting multiplicity. */
function countMissing(originals: readonly string[], survivors: readonly string[]): number {
  const pool = new Map<string, number>();
  for (const s of survivors) pool.set(s, (pool.get(s) ?? 0) + 1);

  let missing = 0;
  for (const o of originals) {
    const n = pool.get(o) ?? 0;
    if (n === 0) missing++;
    else pool.set(o, n - 1);
  }
  return missing;
}
