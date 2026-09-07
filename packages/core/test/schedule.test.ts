import { describe, it, expect } from 'vitest';
import { parseHabit } from '../src/habit.js';
import { isScheduledOn, consistency, shouldNudge, previousScheduledDay } from '../src/schedule.js';
import { weekdayOf, addDays, daysEndingAt, todayLocal, isIsoDate } from '../src/dates.js';

const daily = parseHabit('---\ntype: habit\nname: Read\ncreated: 2026-09-01\n---\n', 'read')!;
const mwf = parseHabit(
  '---\ntype: habit\nname: Exercise\ndays: [mon, wed, fri]\ncreated: 2026-09-01\n---\n',
  'exercise',
)!;

// 2026-09-07 is a Monday; 09-08 Tuesday; 09-09 Wednesday.
describe('dates', () => {
  it('reports local weekdays', () => {
    expect(weekdayOf('2026-09-07')).toBe('mon');
    expect(weekdayOf('2026-09-08')).toBe('tue');
  });

  it('crosses month and year boundaries', () => {
    expect(addDays('2026-09-30', 1)).toBe('2026-10-01');
    expect(addDays('2026-01-01', -1)).toBe('2025-12-31');
    expect(addDays('2028-02-28', 1)).toBe('2028-02-29');
  });

  it('rejects calendar-invalid dates that merely look right', () => {
    expect(isIsoDate('2026-02-30')).toBe(false);
    expect(isIsoDate('2026-13-01')).toBe(false);
    expect(isIsoDate('2026-09-08')).toBe(true);
  });

  it('produces an inclusive ascending window', () => {
    expect(daysEndingAt('2026-09-08', 3)).toEqual(['2026-09-06', '2026-09-07', '2026-09-08']);
    expect(daysEndingAt('2026-09-08', 0)).toEqual([]);
  });

  it('derives today from local calendar fields, not UTC', () => {
    // 23:30 local on the 8th is still the 8th, whatever the timezone offset happens to be.
    expect(todayLocal(new Date(2026, 8, 8, 23, 30))).toBe('2026-09-08');
    expect(todayLocal(new Date(2026, 8, 8, 0, 5))).toBe('2026-09-08');
  });
});

describe('isScheduledOn', () => {
  it('schedules a daily habit every day', () => {
    expect(isScheduledOn(daily, '2026-09-07')).toBe(true);
    expect(isScheduledOn(daily, '2026-09-08')).toBe(true);
  });

  it('schedules a weekday habit only on its days', () => {
    expect(isScheduledOn(mwf, '2026-09-07')).toBe(true); // mon
    expect(isScheduledOn(mwf, '2026-09-08')).toBe(false); // tue
    expect(isScheduledOn(mwf, '2026-09-09')).toBe(true); // wed
  });

  it('never schedules an archived habit', () => {
    const archived = parseHabit('---\ntype: habit\nname: Read\narchived: true\n---\n', 'read')!;
    expect(isScheduledOn(archived, '2026-09-08')).toBe(false);
  });

  it('never schedules a habit before it existed, so history is not retroactively "missed"', () => {
    expect(isScheduledOn(daily, '2026-08-31')).toBe(false);
    expect(isScheduledOn(daily, '2026-09-01')).toBe(true);
  });
});

describe('consistency', () => {
  it('counts only scheduled days, so a weekday habit is not punished for the weekend', () => {
    // Window: 09-07 mon .. 09-11 fri. Scheduled: mon, wed, fri. Completed: mon, wed.
    const completed = new Set(['2026-09-07', '2026-09-09']);
    const result = consistency(mwf, completed, '2026-09-11', 5);
    expect(result.scheduled).toBe(3);
    expect(result.completed).toBe(2);
    expect(result.rate).toBeCloseTo(2 / 3);
  });

  it('returns 0 rather than NaN when nothing was scheduled', () => {
    const result = consistency(mwf, new Set(), '2026-08-01', 3);
    expect(result.scheduled).toBe(0);
    expect(result.rate).toBe(0);
  });

  it('reports one entry per day in the window, oldest first', () => {
    const result = consistency(daily, new Set(['2026-09-08']), '2026-09-08', 3);
    expect(result.days.map((d) => d.date)).toEqual([
      '2026-09-06',
      '2026-09-07',
      '2026-09-08',
    ]);
    expect(result.days.map((d) => d.completed)).toEqual([false, false, true]);
  });
});

describe('never miss twice', () => {
  it('fires only after a missed scheduled day', () => {
    // Missed the 7th, today is the 8th and not yet done.
    expect(shouldNudge(daily, new Set(['2026-09-06']), '2026-09-08')).toBe(true);
  });

  it('stays silent when yesterday was done', () => {
    expect(shouldNudge(daily, new Set(['2026-09-07']), '2026-09-08')).toBe(false);
  });

  it('disappears the moment today is completed, so it can never become a running tally', () => {
    const completed = new Set(['2026-09-06', '2026-09-08']);
    expect(shouldNudge(daily, completed, '2026-09-08')).toBe(false);
  });

  it('stays silent on a day the habit is not scheduled', () => {
    expect(shouldNudge(mwf, new Set(), '2026-09-08')).toBe(false);
  });

  it('measures the previous scheduled day, not merely yesterday', () => {
    // For a Mon/Wed/Fri habit, the day before Monday the 7th is Friday the 4th.
    expect(previousScheduledDay(mwf, '2026-09-07')).toBe('2026-09-04');
    expect(previousScheduledDay(daily, '2026-09-07')).toBe('2026-09-06');
  });
});
