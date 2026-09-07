/**
 * Checkbox line grammar. See section 8 of spec/FORMAT.md.
 *
 * We capture every piece of surrounding syntax (indent, marker, inner spacing) so that toggling a
 * box can rebuild the line with only the status character changed.
 */

export interface Checkbox {
  readonly indent: string;
  readonly marker: string;
  /** Whitespace between the marker and the opening bracket. */
  readonly gap: string;
  /** The single character inside the brackets. */
  readonly status: string;
  /** Whitespace between the closing bracket and the text. */
  readonly pad: string;
  readonly text: string;
  readonly done: boolean;
}

const CHECKBOX_RE = /^(\s*)([-*+]|\d+[.)])(\s+)\[(.)\](\s*)(.*)$/;

export function parseCheckbox(line: string): Checkbox | null {
  const m = CHECKBOX_RE.exec(line);
  if (m === null) return null;
  const [, indent = '', marker = '', gap = '', status = ' ', pad = '', text = ''] = m;
  return { indent, marker, gap, status, pad, text, done: isDoneStatus(status) };
}

/** Only `x` and `X` mean done. Every other character is an incomplete custom status. */
export function isDoneStatus(status: string): boolean {
  return status === 'x' || status === 'X';
}

/** True when the checkbox is at indent level zero, i.e. a real entry rather than a subtask. */
export function isTopLevel(box: Checkbox): boolean {
  return box.indent === '';
}

/**
 * Rebuild a checkbox line with a new completion state, changing nothing else.
 *
 * A custom status character (`/`, `>`, ...) already means "not done", so asking for `done: false`
 * leaves it alone rather than flattening it to a space and destroying the user's intent.
 */
export function setCheckboxDone(line: string, done: boolean): string {
  const box = parseCheckbox(line);
  if (box === null) return line;
  if (box.done === done) return line;
  const status = done ? 'x' : ' ';
  return `${box.indent}${box.marker}${box.gap}[${status}]${box.pad}${box.text}`;
}

/** Rebuild a checkbox line with new trailing text, preserving all leading syntax. */
export function setCheckboxText(line: string, text: string): string {
  const box = parseCheckbox(line);
  if (box === null) return line;
  const pad = box.pad === '' ? ' ' : box.pad;
  return `${box.indent}${box.marker}${box.gap}[${box.status}]${pad}${text}`;
}
