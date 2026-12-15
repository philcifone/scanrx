import { describe, expect, it } from 'vitest';
import { follow, own, unturn } from './roll';
import { defaultSettings } from './types';

describe('roll and frame settings', () => {
  it('a frame like the roll has nothing of its own', () => {
    expect(own(defaultSettings(), defaultSettings())).toEqual([]);
  });

  it('a roll change reaches frames, except what a frame made its own', () => {
    const before = defaultSettings();
    const after = defaultSettings();
    after.conversion.density = 0.5;
    after.conversion.contrast = 1.2;

    const plain = defaultSettings();
    const changed = defaultSettings();
    changed.conversion.density = -1;

    follow(plain, before, after);
    follow(changed, before, after);
    expect(plain.conversion.density).toBe(0.5);
    expect(plain.conversion.contrast).toBe(1.2);
    // Its own density stays; the contrast it shared follows.
    expect(changed.conversion.density).toBe(-1);
    expect(changed.conversion.contrast).toBe(1.2);
    expect(own(changed, after)).toEqual(['conversion.density']);
  });

  it('arrays and the base compare by value and copy, not share', () => {
    const before = defaultSettings();
    const after = defaultSettings();
    after.conversion.base = [0.5, 0.3, 0.2];
    const f = defaultSettings();
    follow(f, before, after);
    expect(f.conversion.base).toEqual([0.5, 0.3, 0.2]);
    expect(f.conversion.base).not.toBe(after.conversion.base);
    expect(own(f, after)).toEqual([]);
  });
});

describe('unturn', () => {
  // A point near the top-left of the source, (0.1, 0.2), seen after each turn.
  const near = ([u, v]: [number, number]) => {
    expect(u).toBeCloseTo(0.1);
    expect(v).toBeCloseTo(0.2);
  };
  it('undoes each quarter turn and the flip', () => {
    // A clockwise quarter turn puts the source's left edge at the top.
    near(unturn(0.8, 0.1, 1, false));
    near(unturn(0.9, 0.8, 2, false));
    near(unturn(0.2, 0.9, 3, false));
    near(unturn(0.9, 0.2, 0, true));
    near(unturn(0.1, 0.2, 0, false));
  });
});
