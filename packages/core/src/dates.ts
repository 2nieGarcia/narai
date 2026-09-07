/**
 * Local calendar dates. See section 6 of spec/FORMAT.md.
 *
 * There are deliberately no timestamps and no timezone handling anywhere in this codebase. A date
 * is a `YYYY-MM-DD` string describing a day on the user's own calendar. Two devices in different
 * timezones therefore cannot disagree about which day a completion belongs to.
 */

export type IsoDate = string;

export const WEEKDAYS = ['sun', 'mon', 'tue', 'wed', 'thu', 'fri', 'sat'] as const;
export type Weekday = (typeof WEEKDAYS)[number];

const ISO_RE = /^(\d{4})-(\d{2})-(\d{2})$/;

interface Parts {
  year: number;
  month: number;
  day: number;
}

function toParts(value: string): Parts | null {
  const m = ISO_RE.exec(value);
  if (m === null) return null;
  const year = Number(m[1]);
  const month = Number(m[2]);
  const day = Number(m[3]);
  // Reject calendar-invalid dates such as 2026-02-30, which the regex alone would accept.
  const probe = new Date(year, month - 1, day);
  if (probe.getFullYear() !== year || probe.getMonth() !== month - 1 || probe.getDate() !== day) {
    return null;
  }
  return { year, month, day };
}

function pad(n: number, width = 2): string {
  return String(n).padStart(width, '0');
}

function format(year: number, month: number, day: number): IsoDate {
  return pad(year, 4) + '-' + pad(month) + '-' + pad(day);
}

export function isIsoDate(value: unknown): value is IsoDate {
  return typeof value === 'string' && toParts(value) !== null;
}

/** Today on the local calendar. `now` is injectable so tests never depend on the wall clock. */
export function todayLocal(now: Date = new Date()): IsoDate {
  return format(now.getFullYear(), now.getMonth() + 1, now.getDate());
}

export function weekdayOf(date: IsoDate): Weekday {
  const parts = toParts(date);
  if (parts === null) throw new RangeError('not a calendar date: ' + date);
  const index = new Date(parts.year, parts.month - 1, parts.day).getDay();
  return WEEKDAYS[index]!;
}

export function addDays(date: IsoDate, delta: number): IsoDate {
  const parts = toParts(date);
  if (parts === null) throw new RangeError('not a calendar date: ' + date);
  const d = new Date(parts.year, parts.month - 1, parts.day);
  d.setDate(d.getDate() + delta);
  return format(d.getFullYear(), d.getMonth() + 1, d.getDate());
}

/** The `count` days ending at and including `end`, in ascending order. */
export function daysEndingAt(end: IsoDate, count: number): IsoDate[] {
  if (count <= 0) return [];
  const out: IsoDate[] = [];
  for (let i = count - 1; i >= 0; i--) out.push(addDays(end, -i));
  return out;
}

export function compareDates(a: IsoDate, b: IsoDate): number {
  return a < b ? -1 : a > b ? 1 : 0;
}

export function isWeekday(value: unknown): value is Weekday {
  return typeof value === 'string' && (WEEKDAYS as readonly string[]).includes(value);
}
