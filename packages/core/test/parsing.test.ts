import { describe, it, expect } from 'vitest';
import { parseHabit, findDuplicateKeys } from '../src/habit.js';
import { parseDaily, splitNote, findSection } from '../src/daily.js';
import { splitLines } from '../src/text.js';
import { parseTasks, extractDue, formatTaskLine } from '../src/tasks.js';
import { resolveEntries } from '../src/resolve.js';
import { parseFrontmatter } from '../src/frontmatter.js';

const readHabit = `---
type: habit
name: Read
identity: Someone who reads
frequency: daily
minimum: 2 pages
created: 2026-09-01
---

Cue: after the charger.
`;

describe('parseHabit', () => {
  it('reads the documented fields', () => {
    const habit = parseHabit(readHabit, 'read')!;
    expect(habit.name).toBe('Read');
    expect(habit.slug).toBe('read');
    expect(habit.minimum).toBe('2 pages');
    expect(habit.created).toBe('2026-09-01');
    expect(habit.archived).toBe(false);
    expect(habit.schedule).toEqual({ kind: 'daily' });
  });

  it('ignores files that are not habits, rather than misreading them', () => {
    expect(parseHabit('---\ntype: note\nname: Shopping\n---\n', 'shopping')).toBeNull();
    expect(parseHabit('---\ntype: habit\n---\n', 'nameless')).toBeNull();
    expect(parseHabit('just prose, no frontmatter\n', 'prose')).toBeNull();
  });

  it('does not throw on malformed YAML, so a half-synced file cannot crash a scan', () => {
    expect(parseHabit('---\ntype: habit\nname: [unclosed\n---\n', 'broken')).toBeNull();
  });

  it('normalises weekday lists into calendar order and drops nonsense', () => {
    const habit = parseHabit(
      '---\ntype: habit\nname: Exercise\ndays: [fri, mon, mon, blursday]\n---\n',
      'exercise',
    )!;
    expect(habit.schedule).toEqual({ kind: 'days', days: ['mon', 'fri'] });
  });

  it('prefers days over frequency when a file specifies both', () => {
    const habit = parseHabit(
      '---\ntype: habit\nname: Exercise\nfrequency: daily\ndays: [wed]\n---\n',
      'exercise',
    )!;
    expect(habit.schedule).toEqual({ kind: 'days', days: ['wed'] });
  });

  it('keeps 2026-09-01 a string rather than letting YAML turn it into a Date', () => {
    const fm = parseFrontmatter(splitLines(readHabit))!;
    expect(fm.data['created']).toBe('2026-09-01');
  });

  it('flags duplicate names and aliases across non-archived habits', () => {
    const a = parseHabit('---\ntype: habit\nname: Read\n---\n', 'read')!;
    const b = parseHabit('---\ntype: habit\nname: read\n---\n', 'read2')!;
    const c = parseHabit('---\ntype: habit\nname: Study\naliases: [Read]\n---\n', 'study')!;
    expect(findDuplicateKeys([a, b])).toEqual(['read']);
    expect(findDuplicateKeys([a, c])).toEqual(['read']);
    // Archived habits are excluded, so retiring a habit frees its name.
    const archived = parseHabit('---\ntype: habit\nname: Read\narchived: true\n---\n', 'old')!;
    expect(findDuplicateKeys([a, archived])).toEqual([]);
  });
});

const daily = `# 2026-09-08

## Habits
- [x] Read - 12 pages
- [ ] Exercise
- [x] Journalling

## Tasks
- [x] Write project notes

## Notes
Slept badly.

### Unknown subheading
Still part of Notes.
`;

describe('parseDaily', () => {
  it('reads habit and task entries with their line numbers', () => {
    const log = parseDaily(daily, '2026-09-08');
    expect(log.habits.map((h) => [h.rawText, h.done])).toEqual([
      ['Read - 12 pages', true],
      ['Exercise', false],
      ['Journalling', true],
    ]);
    expect(log.tasks.map((t) => t.rawText)).toEqual(['Write project notes']);
  });

  it('treats a subheading as part of its parent section', () => {
    const log = parseDaily(daily, '2026-09-08');
    expect(log.notes).toContain('Slept badly.');
    expect(log.notes).toContain('Still part of Notes.');
  });

  it('ends a section at the next heading of equal or shallower level', () => {
    const doc = splitLines(daily);
    const habits = findSection(doc, 'habits')!;
    expect(doc.lines[habits.endIndex]!.text).toBe('## Tasks');
  });

  it('reports a missing section as no data rather than failing', () => {
    const log = parseDaily('# 2026-09-08\n', '2026-09-08');
    expect(log.habits).toEqual([]);
    expect(log.tasks).toEqual([]);
    expect(log.notes).toBe('');
  });

  it('ignores nested checkboxes but counts every top-level marker style', () => {
    const text = '## Habits\n- [x] A\n* [X] B\n+ [ ] C\n1. [ ] D\n    - [x] nested\n';
    expect(parseDaily(text, '2026-09-08').habits.map((h) => h.rawText)).toEqual([
      'A',
      'B',
      'C',
      'D',
    ]);
  });

  it('matches section headings case-insensitively at any level', () => {
    const text = '# 2026-09-08\n#### HABITS\n- [x] Read\n';
    expect(parseDaily(text, '2026-09-08').habits).toHaveLength(1);
  });
});

describe('splitNote', () => {
  it('splits a trailing note from the habit name', () => {
    expect(splitNote('Read - 12 pages')).toEqual({ name: 'Read', note: '12 pages' });
    expect(splitNote('Read — 12 pages')).toEqual({ name: 'Read', note: '12 pages' });
    expect(splitNote('Read: 12 pages')).toEqual({ name: 'Read', note: '12 pages' });
  });

  it('leaves a plain name alone', () => {
    expect(splitNote('Read')).toEqual({ name: 'Read' });
  });
});

describe('resolveEntries', () => {
  const read = parseHabit('---\ntype: habit\nname: Read\n---\n', 'read')!;
  const dashName = parseHabit('---\ntype: habit\nname: Sit - Stand\n---\n', 'sit')!;
  const renamed = parseHabit(
    '---\ntype: habit\nname: Meditate\naliases: [Meditation]\n---\n',
    'meditate',
  )!;

  it('matches by name, case-insensitively, with or without a note', () => {
    const log = parseDaily('## Habits\n- [x] read\n- [x] Read - 12 pages\n', '2026-09-08');
    const { matched, orphans } = resolveEntries(log.habits, [read]);
    expect(orphans).toEqual([]);
    expect(matched).toHaveLength(2);
    expect(matched[1]!.note).toBe('12 pages');
  });

  it('matches a habit whose own name contains a dash, by trying the full text first', () => {
    const log = parseDaily('## Habits\n- [x] Sit - Stand\n', '2026-09-08');
    const { matched, orphans } = resolveEntries(log.habits, [dashName]);
    expect(orphans).toEqual([]);
    expect(matched[0]!.habit.name).toBe('Sit - Stand');
    expect(matched[0]!.note).toBeUndefined();
  });

  it('resolves history through an alias after a rename', () => {
    const log = parseDaily('## Habits\n- [x] Meditation\n', '2026-09-08');
    const { matched } = resolveEntries(log.habits, [renamed]);
    expect(matched[0]!.habit.name).toBe('Meditate');
  });

  it('reports an unmatched line as an orphan instead of discarding it', () => {
    const log = parseDaily('## Habits\n- [x] Journalling\n', '2026-09-08');
    const { matched, orphans } = resolveEntries(log.habits, [read]);
    expect(matched).toEqual([]);
    expect(orphans.map((o) => o.name)).toEqual(['Journalling']);
  });
});

describe('tasks', () => {
  it('accepts all three documented due-date forms', () => {
    expect(extractDue('Review finances (due 2026-09-12)')).toEqual({
      text: 'Review finances',
      due: '2026-09-12',
    });
    expect(extractDue('Renew passport [due:: 2026-10-01]')).toEqual({
      text: 'Renew passport',
      due: '2026-10-01',
    });
    expect(extractDue('Call the bank \u{1F4C5} 2026-09-30')).toEqual({
      text: 'Call the bank',
      due: '2026-09-30',
    });
  });

  it('ignores a date-shaped string that is not a real calendar date', () => {
    expect(extractDue('Something (due 2026-02-30)')).toEqual({
      text: 'Something (due 2026-02-30)',
    });
  });

  it('writes exactly one form', () => {
    expect(formatTaskLine('Pay rent', '2026-09-12', 'plain')).toBe('- [ ] Pay rent (due 2026-09-12)');
    expect(formatTaskLine('Pay rent', '2026-09-12', 'emoji')).toBe(
      '- [ ] Pay rent \u{1F4C5} 2026-09-12',
    );
    expect(formatTaskLine('Pay rent', undefined, 'plain')).toBe('- [ ] Pay rent');
  });

  it('finds tasks under any heading the user invents, and skips subtasks', () => {
    const text = '# Tasks\n- [ ] A\n\n## Someday\n- [ ] B\n    - [ ] not a task\n';
    expect(parseTasks(text).map((t) => t.text)).toEqual(['A', 'B']);
  });
});
