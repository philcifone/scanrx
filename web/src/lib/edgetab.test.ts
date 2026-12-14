import { describe, expect, it } from 'vitest';
import { TAB_BEND, bendRadius, hangingCurve, hangingPath } from './edgetab';

// The same checks as glitchRx's, so the two stay in step.
describe('hanging tabs (the top bar)', () => {
  it('bends at about 28 px, as glitchRx does', () => {
    expect(TAB_BEND).toBeCloseTo(28.24, 1);
  });

  it('keeps that bend at every depth', () => {
    for (const d of [58, 62, 78, 110]) {
      const { s, k } = hangingCurve(d);
      expect(bendRadius(s, d, k)).toBeCloseTo(TAB_BEND, 6);
      expect(s).toBeLessThanOrEqual(52);
      expect(k).toBeGreaterThanOrEqual(0.55);
      expect(k).toBeLessThanOrEqual(0.9);
    }
  });

  it('starts at the foot and ends on the top edge', () => {
    const p = hangingPath(58, 47, 0.7);
    expect(p.startsWith('M 0 0 L 0 58 L 1 58 C ')).toBe(true);
    expect(p.endsWith(' 48 0 Z')).toBe(true);
  });
});
