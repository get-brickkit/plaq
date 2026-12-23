// The page's size, apart from render.ts so that tests can load it without Vite.

export type SizePreset = "auto" | "x" | "square";

/** Image pixels per CSS pixel, unless asked otherwise: the CLI's default. */
export const SCALE = 2;

/**
 * The page for a window of at least `winW` x `winH` with `padding` around it, grown to the size
 * preset's shape. The page ends on a whole image pixel and the window takes up the rest: a
 * background that covers only part of the last row or column would leave it see-through. A
 * hundredth of a pixel over is rounding noise, not a reason for one more. As in src/render.rs.
 */
export function pageSize(winW: number, winH: number, padding: number, size: SizePreset, scale: number) {
  const snap = (v: number) => Math.ceil(v * scale - 0.01) / scale;
  let w = snap(winW + 2 * padding);
  let h = snap(winH + 2 * padding);
  const win = { winW: w - 2 * padding, winH: h - 2 * padding };
  if (size !== "auto") {
    const ratio = size === "x" ? 16 / 9 : 1;
    if (w / h < ratio) w = snap(h * ratio);
    else h = snap(w / ratio);
  }
  return { w, h, ...win };
}
