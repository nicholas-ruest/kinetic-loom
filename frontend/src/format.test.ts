import { describe, expect, it } from 'vitest';
import { formatNumber, formatPercent } from './format';

describe('evidence presentation', () => {
  it('formats bounded metrics without changing their semantics', () => {
    expect(formatPercent(0.125)).toBe('12.5%');
    expect(formatNumber(12.345)).toBe('12.35');
  });
});

