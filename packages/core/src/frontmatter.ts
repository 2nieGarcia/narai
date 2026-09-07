/**
 * YAML frontmatter, read-only.
 *
 * We parse frontmatter but never re-serialise it. Section 9 of spec/FORMAT.md requires that
 * unrecognised keys and the user's original formatting survive a write, and no YAML dumper
 * preserves comments, key order and quoting styles faithfully. Editing frontmatter is therefore a
 * textual line edit, not a load-modify-dump cycle.
 */

import { load, CORE_SCHEMA } from 'js-yaml';
import type { Doc } from './text.js';

export interface Frontmatter {
  readonly data: Record<string, unknown>;
  /** Index of the opening `---` line. */
  readonly startIndex: number;
  /** Index of the closing delimiter line. */
  readonly endIndex: number;
}

const DELIMITER_RE = /^(-{3}|\.{3})\s*$/;

/**
 * Extract frontmatter, or null when the document has none.
 *
 * Returns null rather than throwing on malformed YAML: an unparseable file must be surfaced as
 * read-only, never repaired by overwriting (spec section 9).
 */
export function parseFrontmatter(doc: Doc): Frontmatter | null {
  const first = doc.lines[0];
  if (first === undefined || first.text.trim() !== '---') return null;

  let endIndex = -1;
  for (let i = 1; i < doc.lines.length; i++) {
    if (DELIMITER_RE.test(doc.lines[i]!.text)) {
      endIndex = i;
      break;
    }
  }
  if (endIndex === -1) return null;

  const body = doc.lines
    .slice(1, endIndex)
    .map((line) => line.text)
    .join('\n');

  let parsed: unknown;
  try {
    // CORE_SCHEMA keeps `2026-09-08` a string rather than a Date, and keeps `yes`/`no` strings.
    parsed = load(body, { schema: CORE_SCHEMA });
  } catch {
    return null;
  }

  if (parsed === null || parsed === undefined) return { data: {}, startIndex: 0, endIndex };
  if (typeof parsed !== 'object' || Array.isArray(parsed)) return null;

  return { data: parsed as Record<string, unknown>, startIndex: 0, endIndex };
}

/** Coerce a frontmatter value to a trimmed string, or undefined when absent or not scalar. */
export function asString(value: unknown): string | undefined {
  if (typeof value === 'string') {
    const trimmed = value.trim();
    return trimmed === '' ? undefined : trimmed;
  }
  if (typeof value === 'number' || typeof value === 'boolean') return String(value);
  return undefined;
}

/** Coerce a frontmatter value to a string list, accepting a bare scalar as a single-item list. */
export function asStringList(value: unknown): string[] {
  if (value === null || value === undefined) return [];
  if (Array.isArray(value)) {
    return value.map(asString).filter((s): s is string => s !== undefined);
  }
  const single = asString(value);
  return single === undefined ? [] : [single];
}

export function asBoolean(value: unknown): boolean {
  if (typeof value === 'boolean') return value;
  if (typeof value === 'string') return value.trim().toLowerCase() === 'true';
  return false;
}
