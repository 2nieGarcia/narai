/**
 * End-to-end checks against the golden fixture vault on disk, plus conflict-artifact detection.
 *
 * The fixtures are hand-written Markdown, exactly as a user would type them. If a change to the
 * parser breaks a file a human wrote by hand, that is a regression regardless of what the unit
 * tests say.
 */

import { describe, it, expect } from 'vitest';
import { readFileSync, readdirSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { parseHabit } from '../src/habit.js';
import { parseDaily } from '../src/daily.js';
import { parseTasks } from '../src/tasks.js';
import { resolveEntries } from '../src/resolve.js';
import { consistency, isScheduledOn } from '../src/schedule.js';
import { setHabitDone } from '../src/edits.js';
import { detectConflict, isConflictFile } from '../src/conflicts.js';
import type { Habit } from '../src/habit.js';

const vault = (path: string): string =>
  fileURLToPath(new URL('../../../fixtures/vault/' + path, import.meta.url));

const read = (path: string): string => readFileSync(vault(path), 'utf8');

function loadHabits(): Habit[] {
  const dir = vault('habits');
  return readdirSync(dir)
    .filter((f) => f.endsWith('.md'))
    .map((f) => parseHabit(readFileSync(dir + '/' + f, 'utf8'), f.replace(/\.md$/, '')))
    .filter((h): h is Habit => h !== null);
}

describe('the fixture vault', () => {
  it('loads exactly the files that are habits', () => {
    const habits = loadHabits().map((h) => h.name).sort();
    // not-a-habit.md has `type: note` and must be ignored, never treated as a habit.
    expect(habits).toEqual(['Exercise', 'Meditate', 'Read']);
  });

  it('reads a day written by hand', () => {
    const log = parseDaily(read('daily/2026-09-08.md'), '2026-09-08');
    expect(log.habits.map((h) => h.rawText)).toEqual([
      'Read - 12 pages',
      'Exercise',
      'Journalling',
    ]);
    expect(log.tasks.map((t) => t.rawText)).toEqual([
      'Write project notes',
      'Review finances',
    ]);
    expect(log.notes).toContain('This must survive every edit untouched.');
  });

  it('resolves that day against the habit definitions, surfacing the orphan', () => {
    const log = parseDaily(read('daily/2026-09-08.md'), '2026-09-08');
    const { matched, orphans } = resolveEntries(log.habits, loadHabits());

    expect(matched.map((m) => m.habit.name)).toEqual(['Read', 'Exercise']);
    expect(matched[0]!.note).toBe('12 pages');
    // "Journalling" has no definition. It is reported, not discarded.
    expect(orphans.map((o) => o.name)).toEqual(['Journalling']);
  });

  it('reads tasks including both due-date dialects the fixture uses', () => {
    const tasks = parseTasks(read('tasks.md'));
    expect(tasks.map((t) => t.text)).toEqual([
      'Review finances',
      'Write project notes',
      'Renew passport',
      'Learn to sail',
    ]);
    expect(tasks[0]!.due).toBe('2026-09-12');
    expect(tasks[2]!.due).toBe('2026-10-01');
    expect(tasks[1]!.done).toBe(true);
  });

  it('computes consistency across the recorded days', () => {
    const habits = loadHabits();
    const readHabit = habits.find((h) => h.name === 'Read')!;

    const completed = new Set<string>();
    for (const date of ['2026-09-07', '2026-09-08']) {
      const log = parseDaily(read('daily/' + date + '.md'), date);
      for (const m of resolveEntries(log.habits, habits).matched) {
        if (m.entry.done && m.habit.name === 'Read') completed.add(date);
      }
    }

    const result = consistency(readHabit, completed, '2026-09-08', 2);
    expect(result.scheduled).toBe(2);
    expect(result.completed).toBe(2);
    expect(result.rate).toBe(1);
  });

  it('treats an archived habit as unscheduled but still resolvable through its alias', () => {
    const meditate = loadHabits().find((h) => h.name === 'Meditate')!;
    expect(meditate.archived).toBe(true);
    expect(isScheduledOn(meditate, '2026-09-08')).toBe(false);

    const log = parseDaily('## Habits\n- [x] Meditation\n', '2026-09-08');
    const { matched } = resolveEntries(log.habits, [meditate]);
    expect(matched[0]!.habit.name).toBe('Meditate');
  });

  it('edits a real day without disturbing the prose or the unknown subheading', () => {
    const original = read('daily/2026-09-08.md');
    const result = setHabitDone(original, 'Exercise', true);

    expect(result.changed).toBe(true);
    expect(result.text).toContain('- [x] Exercise');
    expect(result.text).toContain('### A subheading the app does not understand');
    expect(result.text).toContain('Slept badly, kept it to the minimum version.');

    // Exactly one line differs.
    const before = original.split('\n');
    const after = result.text.split('\n');
    expect(after.length).toBe(before.length);
    const changed = before.filter((line, i) => line !== after[i]);
    expect(changed).toEqual(['- [ ] Exercise']);
  });
});

describe('conflict artifacts', () => {
  it('recognises the copies each sync tool leaves behind', () => {
    expect(detectConflict('2026-09-08.sync-conflict-20260908-141530-ABCDEFG.md')).toEqual({
      fileName: '2026-09-08.sync-conflict-20260908-141530-ABCDEFG.md',
      source: 'syncthing',
      originalName: '2026-09-08.md',
    });

    expect(detectConflict('tasks (conflicted copy antonio 2026-09-08).md')?.source).toBe('dropbox');

    // Nextcloud's form is a special case of Dropbox's, so it must not be swallowed by it.
    expect(detectConflict('tasks (conflicted copy 2026-09-08 141530).md')).toEqual({
      fileName: 'tasks (conflicted copy 2026-09-08 141530).md',
      source: 'nextcloud',
      originalName: 'tasks.md',
    });
  });

  it('only treats a OneDrive-style suffix as a conflict inside daily/, where names are dates', () => {
    expect(isConflictFile('2026-09-08-DESKTOP-A1B2C3.md', true)).toBe(true);
    // Elsewhere the same shape is just a filename a user chose.
    expect(isConflictFile('my-notes-about-things.md', false)).toBe(false);
  });

  it('leaves ordinary vault files alone', () => {
    for (const name of ['2026-09-08.md', 'tasks.md', 'read.md', 'habits.config.md']) {
      expect(isConflictFile(name, true)).toBe(false);
    }
  });
});
