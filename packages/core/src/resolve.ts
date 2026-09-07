/**
 * Matching completion lines to habit definitions. See section 7 of spec/FORMAT.md.
 *
 * A line that matches no habit is an orphan: data whose meaning was lost, not garbage. Orphans are
 * surfaced and never deleted, rewritten, or reinterpreted.
 */

import type { Entry } from './daily.js';
import { splitNote } from './daily.js';
import type { Habit } from './habit.js';
import { habitKeys, normaliseKey } from './habit.js';

export interface ResolvedEntry {
  readonly habit: Habit;
  readonly entry: Entry;
  readonly note?: string;
}

export interface Orphan {
  readonly entry: Entry;
  /** The name we failed to match, for display. */
  readonly name: string;
}

export interface Resolution {
  readonly matched: readonly ResolvedEntry[];
  readonly orphans: readonly Orphan[];
}

export function buildHabitIndex(habits: readonly Habit[]): Map<string, Habit> {
  const index = new Map<string, Habit>();
  for (const habit of habits) {
    for (const key of habitKeys(habit)) {
      // First definition wins; duplicates are reported separately by findDuplicateKeys.
      if (!index.has(key)) index.set(key, habit);
    }
  }
  return index;
}

/**
 * Try the entry's full text first, then the text with a trailing note split off. Doing it in that
 * order means a habit whose own name contains a dash or colon still resolves correctly.
 */
export function resolveEntries(
  entries: readonly Entry[],
  habits: readonly Habit[],
): Resolution {
  const index = buildHabitIndex(habits);
  const matched: ResolvedEntry[] = [];
  const orphans: Orphan[] = [];

  for (const entry of entries) {
    const whole = index.get(normaliseKey(entry.rawText));
    if (whole !== undefined) {
      matched.push({ habit: whole, entry });
      continue;
    }

    const { name, note } = splitNote(entry.rawText);
    const partial = index.get(normaliseKey(name));
    if (partial !== undefined) {
      matched.push({ habit: partial, entry, ...(note !== undefined ? { note } : {}) });
      continue;
    }

    orphans.push({ entry, name: entry.rawText });
  }

  return { matched, orphans };
}
