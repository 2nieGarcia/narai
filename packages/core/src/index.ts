/**
 * @keel/core — pure, I/O-free parsing, editing and analysis of a Keel vault.
 *
 * This package never touches a filesystem. It takes file text in and returns file text out, which
 * is what lets the format layer be tested exhaustively without a disk, and lets the desktop shell
 * be replaced without rewriting the product.
 *
 * The normative description of everything here is spec/FORMAT.md. If the two disagree, the spec is
 * correct and this is a bug.
 */

export type { Line, Doc } from './text.js';
export { splitLines, joinLines, replaceLine, insertLines, dominantEnding } from './text.js';

export type { Checkbox } from './checkbox.js';
export {
  parseCheckbox,
  isDoneStatus,
  isTopLevel,
  setCheckboxDone,
  setCheckboxText,
} from './checkbox.js';

export type { IsoDate, Weekday } from './dates.js';
export {
  WEEKDAYS,
  isIsoDate,
  isWeekday,
  todayLocal,
  weekdayOf,
  addDays,
  daysEndingAt,
  compareDates,
} from './dates.js';

export type { Frontmatter } from './frontmatter.js';
export { parseFrontmatter, asString, asStringList, asBoolean } from './frontmatter.js';

export type { Habit } from './habit.js';
export { parseHabit, habitKeys, normaliseKey, findDuplicateKeys } from './habit.js';

export type { SectionName, Section, Entry, DailyLog } from './daily.js';
export { findSection, entriesIn, parseDaily, splitNote } from './daily.js';

export type { ResolvedEntry, Orphan, Resolution } from './resolve.js';
export { buildHabitIndex, resolveEntries } from './resolve.js';

export type { DueFormat, Task } from './tasks.js';
export { extractDue, formatDue, formatTaskLine, parseTasks } from './tasks.js';

export type { DayStatus, Consistency } from './schedule.js';
export { isScheduledOn, consistency, previousScheduledDay, shouldNudge } from './schedule.js';

export type { EditResult } from './edits.js';
export { setLineDone, setTaskDone, setHabitDone, appendTask, newDailyFile } from './edits.js';

export type { ConflictSource, ConflictFile } from './conflicts.js';
export { detectConflict, isConflictFile } from './conflicts.js';
