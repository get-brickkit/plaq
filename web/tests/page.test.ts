import { expect, test } from "bun:test";
import { pageSize } from "../src/plaq/page";

test("the page ends on a whole pixel at every size and scale", () => {
  for (const size of ["auto", "x", "square"] as const) {
    for (const scale of [1, 2, 4]) {
      for (let i = 0; i < 200; i++) {
        const [winW, winH] = [420 + i * 3.37, 90 + i * 22.1];
        const p = pageSize(winW, winH, 64, size, scale);
        for (const v of [p.w, p.h]) expect(Number.isInteger(v * scale)).toBe(true);
        // The window only grows, by less than a pixel.
        for (const d of [p.winW - winW, p.winH - winH]) expect(d > -0.0101 / scale && d < 1 / scale).toBe(true);
      }
    }
  }
});

test("a size preset keeps its shape within a pixel", () => {
  const x = pageSize(661.3, 332.7, 64, "x", 2);
  expect(Math.abs(x.w - (x.h * 16) / 9)).toBeLessThan(1);
  const square = pageSize(661.3, 332.7, 64, "square", 2);
  expect(square.w).toBe(square.h);
});

test("rounding noise does not add a pixel", () => {
  expect(pageSize(742.50004, 300, 64, "auto", 2).w).toBe(870.5);
});
