import { describe, expect, it } from 'vitest';
import { formatMap, formatNumber, formatRelativeTime, formatVerdict, normalizeMap } from './format';

describe('formatMap', () => {
  it('uses friendly names for well-known maps regardless of case', () => {
    expect(formatMap('chernarusplus')).toBe('Chernarus');
    expect(formatMap('ChernarusPlus')).toBe('Chernarus');
    expect(formatMap('enoch')).toBe('Livonia');
    expect(formatMap('sakhal')).toBe('Sakhal');
    expect(formatMap('deerisle')).toBe('Deer Isle');
  });

  it('prettifies unknown maps and handles missing names', () => {
    expect(formatMap('Some_Custom-Map')).toBe('Some Custom Map');
    expect(formatMap('EdenXL')).toBe('Eden XL');
    expect(formatMap('')).toBe('Unknown map');
    expect(formatMap('   ')).toBe('Unknown map');
  });
});

describe('normalizeMap', () => {
  it('folds case and whitespace into one key', () => {
    expect(normalizeMap(' ChernarusPlus ')).toBe('chernarusplus');
    expect(normalizeMap('chernarusplus')).toBe('chernarusplus');
    expect(normalizeMap('')).toBe('unknown');
  });
});

describe('formatNumber', () => {
  it('groups thousands', () => {
    expect(formatNumber(9935)).toBe('9,935');
    expect(formatNumber(42)).toBe('42');
  });
});

describe('formatRelativeTime', () => {
  const now = 1_700_000_000;
  it('describes recent timestamps', () => {
    expect(formatRelativeTime(now, now)).toBe('just now');
    expect(formatRelativeTime(now - 59, now)).toBe('just now');
    expect(formatRelativeTime(now - 60, now)).toBe('1 min ago');
    expect(formatRelativeTime(now - 59 * 60, now)).toBe('59 min ago');
  });

  it('describes hours and days with singular forms', () => {
    expect(formatRelativeTime(now - 3600, now)).toBe('1 hr ago');
    expect(formatRelativeTime(now - 5 * 3600, now)).toBe('5 hr ago');
    expect(formatRelativeTime(now - 86400, now)).toBe('1 day ago');
    expect(formatRelativeTime(now - 3 * 86400, now)).toBe('3 days ago');
  });

  it('never reports a negative age', () => {
    expect(formatRelativeTime(now + 500, now)).toBe('just now');
  });
});

describe('formatVerdict', () => {
  it('names known verdicts and skips absent ones', () => {
    expect(formatVerdict('verified')).toBe('Verified by DZSA');
    expect(formatVerdict('mismatch')).toBe('Version mismatch');
    expect(formatVerdict(null)).toBeNull();
  });
});
