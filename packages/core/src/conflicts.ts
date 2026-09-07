/**
 * Recognising sync conflict artifacts. See section 10 of spec/FORMAT.md.
 *
 * These files are never parsed as vault content and never deleted automatically. The app's only
 * job is to notice them and tell the user, because a conflict copy silently accumulating in a
 * folder is how people discover months later that they lost a week.
 */

export type ConflictSource = 'syncthing' | 'dropbox' | 'nextcloud' | 'onedrive';

export interface ConflictFile {
  readonly fileName: string;
  readonly source: ConflictSource;
  /** The file this is a conflicting copy of, when it can be recovered from the name. */
  readonly originalName: string | null;
}

// Order matters: the Dropbox pattern is a superset of the Nextcloud one, so the more specific
// pattern must be tried first or Nextcloud copies would be mislabelled as Dropbox.
const PATTERNS: ReadonlyArray<{ source: ConflictSource; re: RegExp }> = [
  { source: 'syncthing', re: /^(.*)\.sync-conflict-\d{8}-\d{6}-[^.]+(\.[^.]+)?$/ },
  { source: 'nextcloud', re: /^(.*) \(conflicted copy \d{4}-\d{2}-\d{2}[^)]*\)(\.[^.]+)?$/ },
  { source: 'dropbox', re: /^(.*) \(conflicted copy .+\)(\.[^.]+)?$/ },
];

/**
 * OneDrive appends `-DEVICENAME` before the extension, which is indistinguishable from a filename
 * a user chose. We therefore only flag it inside `daily/`, where names are strictly dates.
 */
const ONEDRIVE_DAILY_RE = /^(\d{4}-\d{2}-\d{2})-(.+)(\.md)$/;

export function detectConflict(fileName: string, inDailyDir = false): ConflictFile | null {
  for (const { source, re } of PATTERNS) {
    const m = re.exec(fileName);
    if (m === null) continue;
    const stem = m[1] ?? '';
    const ext = m[2] ?? '';
    return { fileName, source, originalName: stem === '' ? null : stem + ext };
  }

  if (inDailyDir) {
    const m = ONEDRIVE_DAILY_RE.exec(fileName);
    if (m !== null) {
      return { fileName, source: 'onedrive', originalName: m[1]! + m[3]! };
    }
  }

  return null;
}

export function isConflictFile(fileName: string, inDailyDir = false): boolean {
  return detectConflict(fileName, inDailyDir) !== null;
}
