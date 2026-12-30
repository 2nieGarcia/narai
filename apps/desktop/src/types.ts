// The shapes Rust sends. Mirrors `Screen` in src-tauri/src/main.rs and `TodayView` in keel-core.
import type { StyleId, WinId } from "./ui/backgrounds.js";
import type { PaintingId } from "./ui/paintings.js";

export type IsoDate = string;

export interface HabitToday {
  slug: string;
  name: string;
  identity: string | null;
  minimum: string | null;
  time: string | null;
  done: boolean;
  nudge: boolean;
  goal: HabitGoal | null;
}

/** A habit's target and today's progress. Amounts are thousandths (milli). */
export interface HabitGoal {
  count: number;
  target: number;
  unit: string | null;
  step: number;
  /** Filled by focus sessions on `bucket`. */
  minutes: boolean;
  /** Slug of the counter it follows. */
  counter: string | null;
  bucket: string | null;
}

/** Sent with "habit-ticked" when a habit ticks itself. */
export interface HabitTicked {
  name: string;
  slug: string;
  date: IsoDate;
}

export interface Step {
  text: string;
  done: boolean;
  line_index: number;
}

export interface Task {
  text: string;
  raw_text: string;
  done: boolean;
  due: IsoDate | null;
  tags: string[];
  bucket: string;
  line_index: number;
  steps: Step[];
}

export interface FocusEntry {
  minutes: number;
  label: string | null;
  line_index: number;
  /** Local "HH:MM" the session started, when the line says so. */
  start: string | null;
}

export interface TodayView {
  date: IsoDate;
  habits: HabitToday[];
  tasks: Task[];
  orphans: { date: IsoDate; text: string }[];
  buckets: string[];
  focus_minutes: number;
  /** Lock-in minutes of the last 7 days, oldest first, today last. */
  focus_week: number[];
  focus_log: FocusEntry[];
  duplicate_names: string[];
  counters: CounterToday[];
}

/** All amounts are thousandths (milli): 1.5 is 1500. week is 7 days, oldest first, today last. */
export interface CounterToday {
  slug: string;
  name: string;
  unit: string | null;
  step: number;
  quick: number[];
  target: number | null;
  count: number;
  week: number[];
}

export type PanelId = "calendar" | "time" | "year" | "counters";
/** Beside the clock (counters: at the foot of the sheet), a button in the header, or hidden. */
export type Place = "pin" | "chip" | "off";
/** How the main screen is arranged. */
export interface Shelf extends Record<PanelId, Place> {
  clock: "left" | "center" | "right";
  /** Height of the sheet in percent, 42-88. */
  sheet: number;
  side: "left" | "right";
  wide: boolean;
  fold: boolean;
}

/** A session a crash cut off, up to when Narai was last running. */
export interface CutOff {
  date: IsoDate;
  minutes: number;
  label: string | null;
  start: string | null;
  bucket: string | null;
}

export interface Prefs {
  interrupted_sessions: CutOff[];
  shelf: Shelf;
  /** Habit slugs in the user's order. */
  habit_order: string[];
  counter_shortcuts: { counter: string; add: string; remove: string }[];
  distractions: string[];
  idle_minutes: number;
  pause_minutes: number;
  drift_seconds: number;
  pause_on_drift: boolean;
  close_quits: boolean;
  assistants: boolean;
  /** Who reads the prompt box: "off" | "claude" | "opencode" | "api" | "test". */
  prompt_provider: string;
  shortcut_prompt: string;
  shortcut_speak: string;
  timer_mode: "up" | "down";
  default_length: number;
  daily_goal_hours: number;
  default_due: "none" | "today";
  mode: "system" | "light" | "dark";
  painting: PaintingId;
  window_style: StyleId;
  accent: string;
  motion: "system" | "full" | "subtle" | "off";
  toasts: "stack" | "top";
  toast_seconds: number;
  floating_timer: boolean;
  timer_on_top: boolean;
  pill_spot: string;
  now_spot: string;
  pill_scale: 80 | 100 | 125 | 150;
  now_scale: 80 | 100 | 125 | 150;
  keel_on_top: boolean;
  /** Zoom of the main window in percent. */
  text_size: 80 | 90 | 100 | 110 | 125 | 150;
  week_start: "mon" | "sun";
  /** Hour a new day starts, 0-11. */
  day_start: number;
  priority_buckets: string[];
  /** Bucket the user is working in: null = none, "" = root Tasks. */
  current_bucket: string | null;
  /** iCal feed URLs (secret addresses). */
  calendars: string[];
  /** Ids of the connected Google calendars that are shown. */
  google_calendars: string[];
  /** System-wide shortcuts, e.g. "Ctrl+Alt+K"; "" = off. */
  shortcut_timer: string;
  shortcut_pause: string;
  shortcut_quickadd: string;
  shortcut_now: string;
}

export type Nudge = { kind: "idle"; minutes: number } | { kind: "paused" } | { kind: "drift"; app: string };

export interface Focus {
  label: string | null;
  /** Bucket the lock-in is for ("" = root Tasks); null = none. */
  bucket: string | null;
  /** null = counting up. */
  planned_minutes: number | null;
  elapsed_ms: number;
  remaining_ms: number;
  paused: boolean;
  /** Stopped by Narai while a distraction is in front, not by the user. */
  drift_paused: boolean;
  nudge: Nudge | null;
  drifts: number;
}

/** A project folder whose narai.md is a bucket. */
export interface LinkedFolder {
  bucket: string;
  folder: string;
  state: "ok" | "no_folder" | "no_file" | "unreadable" | "clash";
}

export interface TodayScreen {
  screen: "today";
  links: LinkedFolder[];
  vault: string;
  today: TodayView;
  conflicts: string[];
  unreadable: string[];
  read_only: boolean;
  autostart: boolean;
  popped_out: boolean;
  /** Words for a day and the date each means, counted from the app's today. */
  due_words: [string, IsoDate][];
  focus: Focus | null;
  prefs: Prefs;
  drift_available: boolean;
  /** The What's new page has not been read yet. */
  notes_new: boolean;
  /** The background of each small window. */
  backgrounds: Record<WinId, string>;
}

export type Screen =
  | { screen: "setup"; suggested: string }
  | { screen: "missing"; vault: string; reason: string }
  | TodayScreen;

export interface HabitItem {
  slug: string;
  name: string;
  identity: string | null;
  minimum: string | null;
  time: string | null;
  days: string[] | null;
  cue: string | null;
  archived: boolean;
  /** As typed, e.g. "2.5"; `unit`, `counter` and `bucket` are only set with it. */
  target: string | null;
  unit: string | null;
  counter: string | null;
  bucket: string | null;
}

/** `save_habit`'s `goal`. Leave it out to keep the habit's goal; a blank target clears it. */
export interface GoalForm {
  target: string | null;
  unit: string | null;
  /** A counter's name. */
  counter: string | null;
  /** A bucket path, "Tasks" for the root. */
  bucket: string | null;
}

/** One day of `habit_history`, oldest first. */
export interface HistoryDay {
  date: IsoDate;
  habits: { slug: string; scheduled: boolean; done: boolean }[];
}
