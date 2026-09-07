import { describe, it, expect } from 'vitest';
import { setHabitDone, appendTask, newDailyFile, setTaskDone } from '../src/edits.js';
import { parseTasks } from '../src/tasks.js';

describe('setHabitDone', () => {
  const daily = '# 2026-09-08\n\n## Habits\n- [ ] Read\n- [ ] Exercise\n\n## Notes\nHello.\n';

  it('toggles an existing entry in place', () => {
    const on = setHabitDone(daily, 'Read', true);
    expect(on.changed).toBe(true);
    expect(on.text).toBe('# 2026-09-08\n\n## Habits\n- [x] Read\n- [ ] Exercise\n\n## Notes\nHello.\n');

    const off = setHabitDone(on.text, 'Read', false);
    expect(off.text).toBe(daily);
  });

  it('reports no change when the state already matches, so callers can skip the write', () => {
    expect(setHabitDone(daily, 'Read', false)).toEqual({ text: daily, changed: false });
  });

  it('matches an entry that carries a note, and keeps the note', () => {
    const text = '## Habits\n- [x] Read - 12 pages\n';
    const result = setHabitDone(text, 'Read', false);
    expect(result.text).toBe('## Habits\n- [ ] Read - 12 pages\n');
  });

  it('adds a missing entry to the end of an existing section', () => {
    const result = setHabitDone(daily, 'Meditate', true);
    expect(result.text).toBe(
      '# 2026-09-08\n\n## Habits\n- [ ] Read\n- [ ] Exercise\n- [x] Meditate\n\n## Notes\nHello.\n',
    );
  });

  it('creates the section when the day has none yet', () => {
    const result = setHabitDone(newDailyFile('2026-09-08'), 'Read', true);
    expect(result.text).toBe('# 2026-09-08\n\n## Habits\n- [x] Read\n');
  });

  it('does not write anything to un-tick a habit that was never recorded', () => {
    const text = newDailyFile('2026-09-08');
    expect(setHabitDone(text, 'Read', false)).toEqual({ text, changed: false });
  });

  it('keeps CRLF files on CRLF when inserting', () => {
    const crlf = '# 2026-09-08\r\n\r\n## Habits\r\n- [ ] Read\r\n';
    const result = setHabitDone(crlf, 'Meditate', true);
    expect(result.text).toBe('# 2026-09-08\r\n\r\n## Habits\r\n- [ ] Read\r\n- [x] Meditate\r\n');
    expect(result.text).not.toMatch(/[^\r]\n/);
  });

  it('keeps a file that ends without a newline ending without one', () => {
    const result = setHabitDone('# 2026-09-08', 'Read', true);
    expect(result.text).toBe('# 2026-09-08\n\n## Habits\n- [x] Read');
  });

  it('preserves a leading byte-order mark', () => {
    const result = setHabitDone('﻿## Habits\n- [ ] Read\n', 'Read', true);
    expect(result.text).toBe('﻿## Habits\n- [x] Read\n');
  });
});

describe('appendTask', () => {
  it('appends after the last task without disturbing its subtasks', () => {
    const text = '# Tasks\n\n- [ ] A\n\n## Someday\n- [ ] Learn to sail\n    - [ ] Read about knots\n';
    const result = appendTask(text, 'Pay rent', '2026-09-12', 'plain');
    expect(result.text).toBe(
      '# Tasks\n\n- [ ] A\n\n## Someday\n- [ ] Learn to sail\n    - [ ] Read about knots\n' +
        '- [ ] Pay rent (due 2026-09-12)\n',
    );
  });

  it('appends to a file with no tasks at all', () => {
    const result = appendTask('# Tasks\n', 'First task', undefined, 'plain');
    expect(result.text).toBe('# Tasks\n- [ ] First task\n');
  });

  it('refuses to add an empty task', () => {
    const text = '# Tasks\n';
    expect(appendTask(text, '   ', undefined, 'plain')).toEqual({ text, changed: false });
  });

  it('round-trips through the parser', () => {
    const result = appendTask('# Tasks\n', 'Call the bank', '2026-09-30', 'emoji');
    const tasks = parseTasks(result.text);
    expect(tasks).toHaveLength(1);
    expect(tasks[0]!.text).toBe('Call the bank');
    expect(tasks[0]!.due).toBe('2026-09-30');
    expect(tasks[0]!.done).toBe(false);
  });
});

describe('setTaskDone', () => {
  it('flips the box in place and never moves the line', () => {
    const text = '# Tasks\n- [ ] A\n- [ ] B\n- [ ] C\n';
    const result = setTaskDone(text, 2, true);
    expect(result.text).toBe('# Tasks\n- [ ] A\n- [x] B\n- [ ] C\n');
  });
});

describe('newDailyFile', () => {
  it('is just a title, so unused days leave no empty scaffolding behind', () => {
    expect(newDailyFile('2026-09-08')).toBe('# 2026-09-08\n');
  });
});
