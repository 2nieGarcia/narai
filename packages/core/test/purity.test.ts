/**
 * Architectural guard.
 *
 * @keel/core must never touch a filesystem, a network, a clock it was not handed, or any other
 * ambient capability. That constraint is what lets the format layer be tested exhaustively without
 * a disk, and what makes the desktop shell replaceable without rewriting the product.
 *
 * It is easy to violate by accident and invisible in review once violated, so it is a test.
 */

import { describe, it, expect } from 'vitest';
import { readFileSync, readdirSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

const srcDir = fileURLToPath(new URL('../src/', import.meta.url));

/** Strip comments so prose about "the document" is not mistaken for touching `document`. */
function stripComments(text: string): string {
  return text.replace(/\/\*[\s\S]*?\*\//g, ' ').replace(/(^|[^:])\/\/.*$/gm, '$1');
}

const sources = readdirSync(srcDir)
  .filter((f) => f.endsWith('.ts'))
  .map((f) => {
    const text = readFileSync(srcDir + f, 'utf8');
    return { file: f, text, code: stripComments(text) };
  });

describe('core purity', () => {
  it('has source files to check', () => {
    expect(sources.length).toBeGreaterThan(5);
  });

  it('imports no Node builtins', () => {
    const offenders = sources.filter(({ code }) =>
      /\bfrom\s+['"](node:|fs|path|os|crypto|child_process|http|https|net)['"]/.test(code),
    );
    expect(offenders.map((o) => o.file)).toEqual([]);
  });

  it('uses no require() or dynamic import of ambient modules', () => {
    const offenders = sources.filter(({ code }) => /\brequire\s*\(|\bimport\s*\(/.test(code));
    expect(offenders.map((o) => o.file)).toEqual([]);
  });

  it('reaches for no ambient globals', () => {
    const offenders = sources.filter(({ code }) =>
      /\b(process|globalThis|window|document|localStorage|fetch|XMLHttpRequest)\b/.test(code),
    );
    expect(offenders.map((o) => o.file)).toEqual([]);
  });

  it('never reads the clock implicitly', () => {
    // `todayLocal(now = new Date())` is the single permitted default, and it is injectable so
    // tests never depend on the wall clock. Nothing else may call Date.now() or new Date().
    const offenders = sources.filter(
      ({ file, code }) => file !== 'dates.ts' && /Date\.now\(\)|new Date\(\)/.test(code),
    );
    expect(offenders.map((o) => o.file)).toEqual([]);
  });
});
