// A typed task line: "/word" picks a list or a due day, the rest is the title. No DOM here.

/** The words for a day and the date each means, from `due_words` in keel-core. */
export type DueWords = [string, string][];

export interface Parsed {
  task: string;
  /** "/words" that name neither a bucket nor a day. */
  unknown: string[];
  bucket: string;
  due: string | null;
  /** Buckets the "/word" matched, so Tab cycles only those. */
  matches: string[] | null;
}

/** A bucket's command form: lowercase, spaces as "-" ("School/Math Notes" -> "school/math-notes"). */
export const slug = (b: string): string => (b ? b.toLowerCase().replaceAll(" ", "-") : "tasks");

/** Buckets matching a "/word": the last part starting with it first, then any part containing it. */
function bucketsFor(word: string, buckets: string[]): string[] {
  const w = slug(word);
  const starts = buckets.filter((b) => slug(b).split("/").pop()!.startsWith(w));
  return [...starts, ...buckets.filter((b) => slug(b).includes(w) && !starts.includes(b))];
}

/** "/list Name" or "/bucket Name" -> the new list's name, "" when missing, else null. A list
 * already called "list" keeps "/list" for itself. */
export function newListName(text: string, buckets: string[]): string | null {
  const m = /^\s*\/(bucket|list)(?:\s+(.*))?$/i.exec(text);
  if (!m || (m[1]!.toLowerCase() === "list" && hasList(buckets))) return null;
  return (m[2] ?? "").trim();
}

export const hasList = (buckets: string[]): boolean => buckets.some((b) => slug(b).split("/").pop() === "list");

/** A real YYYY-MM-DD date: 30 February is not one. */
const isDate = (w: string): boolean => {
  const d = new Date(w);
  return /^\d{4}-\d{2}-\d{2}$/.test(w) && !Number.isNaN(d.getTime()) && d.toISOString().startsWith(w);
};

/** `buckets` includes "" (no bucket); `picked` is the bucket chosen beside the text. */
export function parseLine(text: string, o: { buckets: string[]; picked: string; dueWords: DueWords }): Parsed {
  let bucket = o.picked;
  let due: string | null = null;
  let matches: string[] | null = null;
  const keep: string[] = [];
  const unknown: string[] = [];
  for (const word of text.split(/\s+/)) {
    const cmd = word.startsWith("/") && word.length > 1 ? word.slice(1).toLowerCase() : null;
    const d = cmd ? (o.dueWords.find(([w]) => w === cmd)?.[1] ?? (isDate(cmd) ? cmd : null)) : null;
    const found = cmd && !d ? bucketsFor(cmd, o.buckets) : [];
    if (d) due = d;
    else if (found.length) {
      matches = found;
      bucket = found.includes(o.picked) ? o.picked : found[0]!;
    } else {
      keep.push(word);
      if (cmd) unknown.push(word);
    }
  }
  return { unknown, task: keep.join(" ").trim(), bucket, due, matches };
}

export const unknownWarning = (words: string[]): string =>
  `No list or day called ${words.join(" or ")}. Fix it, or press Enter again to keep it as text.`;
