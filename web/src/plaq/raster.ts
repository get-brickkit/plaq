// SVG (+ the dither canvas under it) to a PNG, at 2x like the CLI's default, or `scale`.
import { paintDither } from "./dither";
import { embeddedFontCss } from "./fonts";
import { SCALE } from "./page";
import { renderSvg, type Options } from "./render";

/** The image as a standalone SVG, fonts inline. A dithered background goes in as a PNG under the fades. */
export async function toSvg(o: Options, scale = SCALE): Promise<Blob> {
  const css = (await Promise.all(renderSvg(o).fonts.map(embeddedFontCss))).join("");
  const { svg, w, h, dither } = renderSvg({ ...o, scale, fontCss: css });
  let out = svg;
  if (dither) {
    const canvas = document.createElement("canvas");
    canvas.width = Math.round(w * scale);
    canvas.height = Math.round(h * scale);
    paintDither(canvas, dither, scale);
    out = svg.replace("<rect width=", `<image width="${w}" height="${h}" preserveAspectRatio="none" href="${canvas.toDataURL("image/png")}"/><rect width=`);
  }
  return new Blob([out], { type: "image/svg+xml" });
}

export async function toPng(o: Options, scale = SCALE): Promise<Blob> {
  const first = renderSvg(o);
  // Fonts are inlined: an SVG drawn as an image cannot see the page's @font-face rules.
  const css = (await Promise.all(first.fonts.map(embeddedFontCss))).join("");
  const { svg, w, h, dither } = renderSvg({ ...o, scale, fontCss: css });
  const canvas = document.createElement("canvas");
  canvas.width = Math.round(w * scale);
  canvas.height = Math.round(h * scale);
  if (dither) paintDither(canvas, dither, scale);
  const url = URL.createObjectURL(new Blob([svg], { type: "image/svg+xml" }));
  try {
    const img = new Image();
    img.src = url;
    await img.decode();
    const ctx = canvas.getContext("2d")!;
    // Chrome paints an SVG image's inline fonts only once they have loaded: the first draw primes them.
    const scratch = document.createElement("canvas");
    scratch.width = scratch.height = 8;
    scratch.getContext("2d")!.drawImage(img, 0, 0, 8, 8);
    await new Promise((r) => setTimeout(r, 30));
    ctx.drawImage(img, 0, 0, canvas.width, canvas.height);
  } finally {
    URL.revokeObjectURL(url);
  }
  return new Promise((ok, fail) => canvas.toBlob((b) => (b ? ok(b) : fail(new Error("PNG failed"))), "image/png"));
}
