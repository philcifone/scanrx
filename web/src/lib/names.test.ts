import { describe, expect, it } from "vitest";
import {
  advance,
  bumpPrefix,
  frameNumbers,
  nameOf,
  parseRange,
  stripNumbers,
} from "./names";

describe("names", () => {
  it("reads ranges", () => {
    expect(parseRange("1-7")).toEqual([1, 7]);
    expect(parseRange(" 2 - 5 ")).toEqual([2, 5]);
    expect(parseRange("3")).toEqual([3, 3]);
    expect(parseRange("7-1")).toBeNull();
    expect(parseRange("0-4")).toBeNull();
    expect(parseRange("a")).toBeNull();
  });

  it("gives holder strips the next sheet strips, wrapping", () => {
    expect(stripNumbers([1, 2], 3, [1, 7])).toEqual({ 1: 3, 2: 4 });
    expect(stripNumbers([2, 1, 2], 7, [1, 7])).toEqual({ 1: 7, 2: 1 });
  });

  it("numbers frames along a strip, from the right when upside down", () => {
    const boxes = [
      { id: 10, x: 0.5 },
      { id: 11, x: 0.1 },
      { id: 12, x: 0.3 },
    ];
    expect(frameNumbers(boxes, 1, false)).toEqual({ 11: 1, 12: 2, 10: 3 });
    expect(frameNumbers(boxes, 1, true)).toEqual({ 10: 1, 12: 2, 11: 3 });
  });

  it("moves to the next batch, and the next sheet after the last strip", () => {
    expect(advance("MB1068", 4, [1, 7])).toEqual({ prefix: "MB1068", next: 5 });
    expect(advance("MB1068", 7, [1, 7])).toEqual({ prefix: "MB1069", next: 1 });
    expect(bumpPrefix("C009")).toBe("C010");
    expect(bumpPrefix("roll")).toBe("roll");
  });

  it("names a frame", () => {
    expect(nameOf("MB1068", 4, 1)).toBe("MB1068-4-1");
    expect(nameOf(" ", 4, 1)).toBe("4-1");
  });
});
