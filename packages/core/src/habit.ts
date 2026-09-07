/**
 * Habit definitions. See section 3 of spec/FORMAT.md.
 *
 * Habit files are cold: they are written when the user edits a habit and never by the act of
 * completing one. That is what keeps them out of sync conflicts.
 */

import { splitLines } from './text.js';
import { parseFrontmatter, asString, asStringList, asBoolean } from './frontmatter.js';
import { isWeekday, isIsoDate, WEEKDAYS } from './dates.js';
import type { Weekday, IsoDate } from './dates.js';

export interface Habit {
  /** Filename stem. Not semantically meaningful; `name` is the identity. */
  readonly slug: string;
  readonly name: string;
  readonly aliases: readonly string[];
  /** `daily` means every day; `days` means only the listed weekdays. */
  readonly schedule: { kind: 'daily' } | { kind: 'days'; days: readonly Weekday[] };
  readonly identity?: string;
  readonly minimum?: string;
  readonly created?: IsoDate;
  readonly archived: boolean;
}

/**
 * Parse a habit file. Returns null when the file is not a habit (missing `type: habit` or `name`),
 * which is how unrelated Markdown living in the vault is ignored rather than misread.
 */
export function parseHabit(text: string, slug: string): Habit | null {
  const fm = parseFrontmatter(splitLines(text));
  if (fm === null) return null;

  const type = asString(fm.data['type']);
  if (type?.toLowerCase() !== 'habit') return null;

  const name = asString(fm.data['name']);
  if (name === undefined) return null;

  const created = asString(fm.data['created']);
  const identity = asString(fm.data['identity']);
  const minimum = asString(fm.data['minimum']);

  return {
    slug,
    name,
    aliases: asStringList(fm.data['aliases']),
    schedule: parseSchedule(fm.data),
    ...(identity !== undefined ? { identity } : {}),
    ...(minimum !== undefined ? { minimum } : {}),
    ...(created !== undefined && isIsoDate(created) ? { created } : {}),
    archived: asBoolean(fm.data['archived']),
  };
}

/**
 * `days` wins over `frequency` when both are present, and an unrecognised or absent frequency
 * falls back to daily. A tolerant reader must not drop a habit just because its schedule is odd.
 */
function parseSchedule(data: Record<string, unknown>): Habit['schedule'] {
  const days = asStringList(data['days'])
    .map((d) => d.slice(0, 3).toLowerCase())
    .filter(isWeekday);

  if (days.length > 0) {
    // Deduplicate and store in calendar order so comparisons and display are stable.
    const unique = WEEKDAYS.filter((d) => days.includes(d));
    return { kind: 'days', days: unique };
  }
  return { kind: 'daily' };
}

/** All names this habit answers to, for matching completion lines (spec section 7). */
export function habitKeys(habit: Habit): string[] {
  return [habit.name, ...habit.aliases].map(normaliseKey);
}

export function normaliseKey(value: string): string {
  return value.trim().toLowerCase();
}

/**
 * Names and aliases must be unique across non-archived habits. Returns the keys that collide, so
 * the app can refuse to create an ambiguous habit rather than silently mis-attributing history.
 */
export function findDuplicateKeys(habits: readonly Habit[]): string[] {
  const seen = new Set<string>();
  const duplicates = new Set<string>();
  for (const habit of habits) {
    if (habit.archived) continue;
    for (const key of habitKeys(habit)) {
      if (seen.has(key)) duplicates.add(key);
      seen.add(key);
    }
  }
  return [...duplicates].sort();
}
