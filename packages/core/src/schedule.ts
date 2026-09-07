/**
 * When is a habit due, and how consistent has it been?
 *
 * Section 9 of the plan: no raw streak counter. A number that resets to zero is the mechanism that
 * turns one missed day into quitting. We expose a completion rate, a day-by-day window, and a
 * single "never miss twice" nudge instead.
 */

import { weekdayOf, addDays, daysEndingAt, compareDates } from './dates.js';
import type { IsoDate } from './dates.js';
import type { Habit } from './habit.js';

/** Archived habits are never scheduled, and a habit is not scheduled before it existed. */
export function isScheduledOn(habit: Habit, date: IsoDate): boolean {
  if (habit.archived) return false;
  if (habit.created !== undefined && compareDates(date, habit.created) < 0) return false;
  if (habit.schedule.kind === 'daily') return true;
  return habit.schedule.days.includes(weekdayOf(date));
}

export interface DayStatus {
  readonly date: IsoDate;
  readonly scheduled: boolean;
  readonly completed: boolean;
}

export interface Consistency {
  readonly days: readonly DayStatus[];
  /** Scheduled days within the window. */
  readonly scheduled: number;
  /** Scheduled days that were completed. */
  readonly completed: number;
  /** completed / scheduled, or 0 when nothing was scheduled. Never NaN. */
  readonly rate: number;
}

export function consistency(
  habit: Habit,
  completed: ReadonlySet<IsoDate>,
  endDate: IsoDate,
  windowDays = 30,
): Consistency {
  const days: DayStatus[] = daysEndingAt(endDate, windowDays).map((date) => ({
    date,
    scheduled: isScheduledOn(habit, date),
    completed: completed.has(date),
  }));

  let scheduledCount = 0;
  let completedCount = 0;
  for (const day of days) {
    if (!day.scheduled) continue;
    scheduledCount++;
    if (day.completed) completedCount++;
  }

  return {
    days,
    scheduled: scheduledCount,
    completed: completedCount,
    rate: scheduledCount === 0 ? 0 : completedCount / scheduledCount,
  };
}

/** The most recent scheduled day strictly before `date`, or null if none within `lookback`. */
export function previousScheduledDay(
  habit: Habit,
  date: IsoDate,
  lookback = 14,
): IsoDate | null {
  for (let i = 1; i <= lookback; i++) {
    const candidate = addDays(date, -i);
    if (isScheduledOn(habit, candidate)) return candidate;
  }
  return null;
}

/**
 * "Never miss twice": the one place this app is allowed to be assertive.
 *
 * Fires only when today is scheduled, today is not yet done, and the previous scheduled day was
 * missed. It disappears the moment the habit is completed, so it can never accumulate into a
 * running tally of failure.
 */
export function shouldNudge(
  habit: Habit,
  completed: ReadonlySet<IsoDate>,
  today: IsoDate,
): boolean {
  if (!isScheduledOn(habit, today)) return false;
  if (completed.has(today)) return false;
  const previous = previousScheduledDay(habit, today);
  if (previous === null) return false;
  return !completed.has(previous);
}
