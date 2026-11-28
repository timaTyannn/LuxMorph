/** The ring's geometry (`geometry.ts`): sectors by angle, their paths, the small circle's place. */
import { describe, expect, test } from "bun:test";
import { C, R_IN, R_OUT, SIDE, labelAt, placeSmall, sectorAt, sectorPath } from "./geometry.ts";

describe("which sector is under the cursor", () => {
  test("sector 0 is centred on the top, then clockwise", () => {
    expect(sectorAt(C, C - 100, 6)).toBe(0);
    expect(sectorAt(C + 100, C - 30, 6)).toBe(1);
    expect(sectorAt(C, C + 100, 6)).toBe(3);
    expect(sectorAt(C - 100, C - 30, 6)).toBe(5);
  });
  test("the centre chooses nothing; past the outer edge still counts", () => {
    expect(sectorAt(C, C, 6)).toBe(-1);
    expect(sectorAt(C + R_IN - 1, C, 6)).toBe(-1);
    expect(sectorAt(C, 2, 6)).toBe(0);
    expect(sectorAt(SIDE, C, 4)).toBe(1);
    expect(sectorAt(C, 2, 0)).toBe(-1);
  });
  test("one sector: the whole ring", () => {
    expect([sectorAt(C, 20, 1), sectorAt(300, C, 1), sectorAt(C, 300, 1)]).toEqual([0, 0, 0]);
  });
});

describe("paths and labels", () => {
  test("every sector is a closed path inside the window", () => {
    for (const n of [1, 2, 4, 6, 7, 8]) {
      for (let i = 0; i < n; i++) {
        const d = sectorPath(i, n);
        expect(d.startsWith("M")).toBe(true);
        expect(d.endsWith("Z")).toBe(true);
        const nums = d.match(/-?\d+(\.\d+)?/g)!.map(Number);
        expect(nums.every((v) => v >= -0.5 && v <= SIDE + 0.5)).toBe(true);
      }
    }
  });
  test("a label stands at r 97 and pushes out along its middle", () => {
    const top = labelAt(0, 6);
    expect([Math.round(top.x), Math.round(top.y), Math.round(top.dx), Math.round(top.dy)]).toEqual([C, C - 97, 0, -6]);
    const right = labelAt(1, 4);
    expect([Math.round(right.x), Math.round(right.y), Math.round(right.dx)]).toEqual([C + 97, C, 6]);
    expect(R_OUT).toBe(130);
  });
});

describe("the small circle and its plaque", () => {
  test("the plaque right of the circle, left when there is no room", () => {
    const right = placeSmall({ x: 60, y: 160 }, 120, 28);
    expect(right.left).toBe(false);
    expect([right.x, right.w, right.h]).toEqual([38, 172, 44]);
    const left = placeSmall({ x: 280, y: 160 }, 120, 28);
    expect(left.left).toBe(true);
    expect(left.x + left.w).toBe(302);
  });
  test("always inside the window", () => {
    for (const at of [
      { x: 0, y: 0 },
      { x: SIDE, y: SIDE },
      { x: 160, y: 2 },
    ]) {
      const b = placeSmall(at, 400, 60);
      expect(b.x >= 4 && b.y >= 4 && b.x + b.w <= SIDE - 4 && b.y + b.h <= SIDE - 4).toBe(true);
    }
  });
});
