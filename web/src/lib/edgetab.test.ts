import { describe, expect, it } from 'vitest';
import { TAB_BEND, bendRadius, TAB_THICK, hangingCurve, tabShape } from './edgetab';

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

  it('ends on the top edge, its side thinning to nothing there', () => {
    const right = tabShape(172, 48, hangingCurve(48), false);
    expect(right.face.endsWith(' 172 0 Z')).toBe(true);
    expect(right.side.endsWith(' 172 0 Z')).toBe(true);
    expect(right.side).toContain(`L -8 ${48 + TAB_THICK} `);
  });

  it('shows its side along the curve only where the light leans that way', () => {
    const left = tabShape(140, 48, hangingCurve(48), true);
    expect(left.face.endsWith(' 140 0 Z')).toBe(true);
    expect(left.side.endsWith(' 143.4 0 Z')).toBe(true);
  });
});
