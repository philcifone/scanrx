import { describe, expect, it } from "vitest";
import { readingOrder } from "./pages";

const box = (id: number, x: number, y: number, w = 0.3, h = 0.2) => ({
  id,
  x,
  y,
  w,
  h,
});
const ids = (bs: ReturnType<typeof box>[]) => readingOrder(bs).map((b) => b.id);

describe("readingOrder", () => {
  it("reads two prints side by side left to right, whichever is a hair higher", () => {
    expect(ids([box(1, 0.1, 0.1), box(2, 0.6, 0.099)])).toEqual([1, 2]);
    expect(ids([box(1, 0.1, 0.099), box(2, 0.6, 0.1)])).toEqual([1, 2]);
    expect(ids([box(2, 0.6, 0.1), box(1, 0.1, 0.13)])).toEqual([1, 2]);
  });

  it("starts a new row once a top is half a box lower", () => {
    expect(ids([box(1, 0.6, 0.1), box(2, 0.1, 0.25)])).toEqual([1, 2]);
  });

  it("reads a two-by-two grid in rows", () => {
    const grid = [
      box(4, 0.55, 0.52),
      box(1, 0.05, 0.05),
      box(3, 0.05, 0.5),
      box(2, 0.55, 0.03),
    ];
    expect(ids(grid)).toEqual([1, 2, 3, 4]);
  });

  it("measures half the shorter box: a tall page beside a small print", () => {
    // A small print 0.05 tall, its top 0.04 below a tall page's: past half
    // its own height, so it is a row of its own.
    expect(
      ids([box(1, 0.6, 0.1, 0.3, 0.8), box(2, 0.1, 0.14, 0.2, 0.05)]),
    ).toEqual([1, 2]);
    expect(
      ids([box(1, 0.6, 0.1, 0.3, 0.8), box(2, 0.1, 0.11, 0.2, 0.05)]),
    ).toEqual([2, 1]);
  });
});
