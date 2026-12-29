// Tags in a task's text, read the way keel-core reads them (TAG_PATTERN in tasks.rs). No DOM.
const TAG = /(^|\s)#([\p{L}\p{M}\p{Nd}_/-]+)/gu;
const digits = /^\p{Nd}+$/u;

/** The tags written in `text`, without the `#`. */
export const tagsOf = (text: string): string[] => [...text.matchAll(TAG)].map((m) => m[2]!).filter((t) => !digits.test(t));

/** A task's name as shown: its text without the tags. A task that is only tags keeps them. */
export function withoutTags(text: string): string {
  const out = text.replace(TAG, (m: string, _space: string, tag: string) => (digits.test(tag) ? m : ""));
  return out === text ? text : out.trim() || text;
}

export const sameTag = (a: string, b: string): boolean => a.toLowerCase() === b.toLowerCase();

/** The distinct tags of the open tasks, first spelling kept, A to Z. */
export function allTags(tasks: { done: boolean; tags: string[] }[]): string[] {
  const seen = new Map<string, string>();
  for (const t of tasks) {
    if (t.done) continue;
    for (const tag of t.tags) if (!seen.has(tag.toLowerCase())) seen.set(tag.toLowerCase(), tag);
  }
  return [...seen.values()].sort((a, b) => a.localeCompare(b));
}

/** For a typed "#wo": the tags starting with it, then those containing it. "#81" is an issue number, not a tag. */
export function tagSuggestions(word: string, tags: string[]): string[] {
  const typed = word.replace(/^#/, "").toLowerCase();
  if (digits.test(typed)) return [];
  const starts = tags.filter((t) => t.toLowerCase().startsWith(typed));
  return [...starts, ...tags.filter((t) => !starts.includes(t) && t.toLowerCase().includes(typed))].slice(0, 6);
}

/** Whether Enter takes the highlighted suggestion. A whole tag, or a new one, is left as typed. */
export function enterTakesTag(word: string, sugg: string[], hi: number): boolean {
  const typed = word.replace(/^#/, "");
  const top = sugg[hi];
  if (!typed || !top || sugg.some((t) => sameTag(t, typed))) return false;
  return hi > 0 || top.toLowerCase().startsWith(typed.toLowerCase());
}
