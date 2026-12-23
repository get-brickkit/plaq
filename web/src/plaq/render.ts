// Port of src/render.rs svg(): lays out a ray.so-style window as SVG. Sizes follow ray.so's CSS.
// Text is drawn as <text> on the monospace grid (one cell per character, no kerning; calt and liga on unless ligatures is false).
import { fill, parseColor, stop, stroke, type Rgba } from "./color";
import { family, findFont, FONTS, fontMetrics, interMetrics, interWidth, type FontId } from "./fonts";
import { draw, lookFor, type Look } from "./looks";
import { pageSize, SCALE, type SizePreset } from "./page";
import { foreground, isDark, themeColor, type Theme } from "./theme";
import type { Geom } from "./expr";

export const PADDINGS = [16, 32, 64, 128] as const;
const LETTER_SPACING = 0.1;
/** The Brick knot, from www/public/brand/logo.svg (viewBox 0 0 1254 1254). */
export const LOGO = [
  "M870 412 L869 697 L739 771 L916 877 L1071 788 L1070 527 Z",
  "M626 150 L183 403 L183 722 L372 846 L372 514 L626 371 L627 505 L410 629 L410 842 L783 1073 L920 995 L919 902 L470 633 L630 540 L830 658 L830 266 Z",
];

export interface Token { text: string; color: Rgba | null; bold: boolean }
export interface Options {
  code: string;
  /** One list of tokens per line of `code`; missing lines draw in the foreground. */
  tokens: Token[][];
  /** The language's display name, for looks that show one. */
  language: string;
  theme: Theme;
  dark?: boolean;
  title?: string;
  padding: number;
  background: boolean;
  lineNumbers?: boolean;
  highlight?: [number, number][];
  font?: string;
  size?: SizePreset;
  /** Pixels per CSS pixel of the image this is for: the page ends on a whole one. SCALE when unset. */
  scale?: number;
  /** @font-face rules to inline, for export. */
  fontCss?: string;
  /** Programming ligatures (OpenType calt and liga) in the code; on unless false. */
  ligatures?: boolean;
}
export interface Rendered {
  svg: string; w: number; h: number; dither: Dither | null; fonts: FontId[];
  /** Where the code sits, for an editor laid over it. */
  code: { x: number; y: number; w: number; h: number; size: number; line: number; font: FontId; color: Rgba; accent: Rgba };
}
export interface Dither { bg: Rgba; accent: Rgba }

const esc = (s: string) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
const n = (v: number) => +v.toFixed(3);

export function renderSvg(o: Options): Rendered {
  const { theme } = o;
  const dark = isDark(theme, o.dark);
  const fg = foreground(theme, dark);
  const look: Look = lookFor(theme, dark);
  const st = look.style;
  const font = findFont(o.font ?? theme.font);
  const size = st.fontSize;
  const m = fontMetrics(font, size);
  const adv = m.adv0 + LETTER_SPACING;
  const p = o.padding;

  const code = o.code.replace(/\t/g, "  ");
  const rows = code.split("\n");
  const lines = o.tokens;
  const cols = Math.max(0, ...rows.map((l) => Array.from(l.replace(/\r$/, "")).length));
  const gutter = (o.lineNumbers ?? theme.lineNumbers ?? false) ? String(Math.max(rows.length, 1)).length * adv + 20 : 0;

  const titleText = o.title && st.showTitle && st.bar > 0 ? o.title : undefined;
  const titleSize = st.titleSize;
  const titleW = titleText
    ? st.titleMono
      ? Array.from(titleText).length * (fontMetrics(font, titleSize).adv0 + st.titleSpacing)
      : interWidth(titleText, titleSize, st.titleSpacing)
    : 0;
  const titleCap = st.titleMono ? fontMetrics(font, titleSize).cap : interMetrics(titleSize).cap;
  const label = st.label && {
    ...st.label,
    font: st.label.font ? findFont(st.label.font) : null,
    w: st.label.font
      ? Array.from(o.language).length * fontMetrics(findFont(st.label.font), st.label.size).adv0
      : interWidth(o.language, st.label.size, 0),
  };
  // Room right of the title: the label and its inset after a 12px gap, as ray.so's flex header leaves.
  const right = label ? 12 + label.w + label.inset : 14;
  const titleRoom = st.titleX !== null ? st.titleX + titleW + right : Math.max(2 * 92 + titleW, titleW + 2 * right);
  const minW = Math.max(2 * st.padX + Math.max(gutter + cols * adv, 28 * adv), titleRoom);
  const minH = st.bar + st.padTop + rows.length * st.line + st.padBottom;
  const { w, h, winW, winH } = pageSize(minW, minH, p, o.size ?? "auto", o.scale ?? SCALE);
  const wx = (w - winW) / 2;
  const wy = (h - winH) / 2;
  const r = st.radius;

  const cy = wy + st.barCy;
  const title = titleText ? {
    text: titleText,
    x: st.titleX !== null ? wx + st.titleX : wx + (winW - titleW) / 2,
    baseline: cy + titleCap / 2,
    w: titleW,
    size: titleSize,
  } : null;
  const geom: Geom = {
    w, h, padding: p, wx, wy, win_w: winW, win_h: winH, dark: dark ? 1 : 0, background: o.background ? 1 : 0,
    title_x: title?.x ?? 0, title_baseline: title?.baseline ?? 0, title_w: title?.w ?? 0, title_size: title?.size ?? 0,
  };
  const shadows = o.background || st.shadowsWithoutBackground;
  const used = new Set<FontId>([font]);

  let s = `<svg xmlns="http://www.w3.org/2000/svg" width="${n(w)}" height="${n(h)}" viewBox="0 0 ${n(w)} ${n(h)}">`;
  if (o.fontCss) s += `<defs><style>${o.fontCss}</style></defs>`;

  if (o.background) {
    s += "<defs>";
    const bg = themeColor(theme, dark, "--brick-background") ?? fg;
    if (look.background === "dither") {
      // The hero's fades over its dither (.brick-hero::after); the dither canvas sits underneath.
      s += `<linearGradient id="top" x1="0" y1="0" x2="0" y2="1"><stop offset="0" ${stop(bg)}/><stop offset="0.18" ${stop({ ...bg, a: 0 })}/></linearGradient><linearGradient id="bottom" x1="0" y1="1" x2="0" y2="0"><stop offset="0.06" ${stop(bg)}/><stop offset="0.52" ${stop({ ...bg, a: 0 })}/></linearGradient>`;
    } else if (look.background === "gradient") {
      const from = parseBg(theme.background.from);
      const to = parseBg(theme.background.to);
      // CSS linear-gradient(140deg): the line runs at 140 degrees from "to top", long enough to reach the corners.
      const rad = (140 * Math.PI) / 180;
      const [sin, cos] = [Math.sin(rad), Math.cos(rad)];
      const half = (w * Math.abs(sin) + h * Math.abs(cos)) / 2;
      const [cx, cyy, dx, dy] = [w / 2, h / 2, sin * half, -cos * half];
      s += `<linearGradient id="bg" gradientUnits="userSpaceOnUse" x1="${n(cx - dx)}" y1="${n(cyy - dy)}" x2="${n(cx + dx)}" y2="${n(cyy + dy)}"><stop offset="0" ${stop(from)}/><stop offset="1" ${stop(to)}/></linearGradient>`;
    }
    s += "</defs>";
    if (look.background === "dither") s += `<rect width="${n(w)}" height="${n(h)}" fill="url(#top)"/><rect width="${n(w)}" height="${n(h)}" fill="url(#bottom)"/>`;
    else if (look.background === "gradient") s += `<rect width="${n(w)}" height="${n(h)}" fill="url(#bg)"/>`;
    else if (typeof look.background === "object") s += `<rect width="${n(w)}" height="${n(h)}" ${fill(look.background.solid)}/>`;
  }
  s += draw(look.under, geom, "pu");
  if (shadows && st.shadows.length) {
    // A box-shadow is not drawn under its box, so the shadows are masked to outside the window.
    s += `<defs><mask id="outside" maskUnits="userSpaceOnUse" x="0" y="0" width="${n(w)}" height="${n(h)}"><rect width="${n(w)}" height="${n(h)}" fill="white"/><rect x="${n(wx)}" y="${n(wy)}" width="${n(winW)}" height="${n(winH)}" rx="${r}" fill="black"/></mask>`;
    st.shadows.forEach(([, blur], i) => {
      s += `<filter id="s${i}" filterUnits="userSpaceOnUse" x="0" y="0" width="${n(w)}" height="${n(h)}"><feGaussianBlur stdDeviation="${blur / 2}"/></filter>`;
    });
    s += '</defs><g mask="url(#outside)">';
    st.shadows.forEach(([dy, , spread, c], i) => {
      s += `<rect x="${n(wx - spread)}" y="${n(wy + dy - spread)}" width="${n(winW + 2 * spread)}" height="${n(winH + 2 * spread)}" rx="${r}" ${fill(c)} filter="url(#s${i})"/>`;
    });
    s += "</g>";
  }
  s += `<rect x="${n(wx)}" y="${n(wy)}" width="${n(winW)}" height="${n(winH)}" rx="${r}" ${fill(st.window)}/>`;
  for (const [out, width, c] of st.rings) {
    s += `<rect x="${n(wx - out)}" y="${n(wy - out)}" width="${n(winW + 2 * out)}" height="${n(winH + 2 * out)}" rx="${Math.max(r + out, 0)}" fill="none" stroke-width="${width}" ${stroke(c)}/>`;
  }
  if (st.barRule) s += `<rect x="${n(wx)}" y="${n(wy + st.bar - 1)}" width="${n(winW)}" height="1" ${fill(st.barRule)}/>`;
  if (st.dotR > 0) {
    for (let i = 0; i < 3; i++) s += `<circle cx="${n(wx + st.dotX + i * st.dotStep)}" cy="${n(cy)}" r="${st.dotR}" ${fill(st.dotColor)}/>`;
  }
  const inter = `font-family="${family("inter")}" font-weight="500"`;
  if (title) {
    const face = st.titleMono ? `font-family="${family(font)}"` : inter;
    s += `<text x="${n(title.x)}" y="${n(title.baseline)}" ${face} font-size="${title.size}" letter-spacing="${st.titleSpacing}" ${fill(st.titleColor)}>${esc(title.text)}</text>`;
  }
  if (label) {
    const face = label.font ? `font-family="${family(label.font)}"` : inter;
    if (label.font) used.add(label.font);
    const cap = label.font ? fontMetrics(label.font, label.size).cap : interMetrics(label.size).cap;
    s += `<text x="${n(wx + winW - label.inset - label.w)}" y="${n(wy + label.cy + cap / 2)}" ${face} font-size="${label.size}" ${fill(label.color)}>${esc(o.language)}</text>`;
  }

  const codeX = wx + st.padX + gutter;
  const hl = o.highlight ?? [];
  s += `<g font-family="${family(font)}" font-size="${size}" letter-spacing="${LETTER_SPACING}" style="font-kerning:none;${o.ligatures === false ? 'font-variant-ligatures:none;font-feature-settings:\'calt\' 0,\'liga\' 0' : 'font-variant-ligatures:normal;font-feature-settings:\'calt\' 1,\'liga\' 1'}">`;
  for (let i = 0; i < rows.length; i++) {
    const top = wy + st.bar + st.padTop + i * st.line;
    const baseline = top + (st.line - (m.ascent - m.descent)) / 2 + m.ascent;
    const lit = hl.some(([a, b]) => i + 1 >= a && i + 1 <= b);
    if (lit) {
      s += `<rect x="${n(wx)}" y="${n(top)}" width="${n(winW)}" height="${st.line}" ${fill(st.highlightBg)}/>`;
      s += `<rect x="${n(wx)}" y="${n(top)}" width="2" height="${st.line}" ${fill(st.highlightBar)}/>`;
    }
    const dim = st.dimOthers !== null && !lit && hl.length > 0;
    if (dim) s += `<g opacity="${st.dimOthers}">`;
    if (gutter > 0) {
      const num = String(i + 1);
      s += `<text x="${n(codeX - 20 - num.length * adv)}" y="${n(baseline)}" ${fill(st.lineNumber ?? { ...fg, a: fg.a * 0.35 })}>${num}</text>`;
    }
    let col = 0;
    for (const t of lines[i] ?? []) {
      const color = t.color ?? fg;
      let run = "";
      let start = 0;
      const flush = () => {
        if (run) s += `<text x="${n(codeX + start * adv)}" y="${n(baseline)}" ${fill(color)}${t.bold ? ' font-weight="700"' : ""}>${esc(run)}</text>`;
        run = "";
      };
      for (const ch of t.text.replace(/[\r\n]+$/, "")) {
        if (/\s/.test(ch)) flush();
        else {
          if (!run) start = col;
          run += ch;
        }
        col++;
      }
      flush();
    }
    if (dim) s += "</g>";
  }
  s += "</g>";
  s += draw(look.over, geom, "po");

  if (o.background && theme.watermark && p >= 32) {
    // The mark sits on the background: the Brick theme's follows its mode, the others' are fixed.
    const mark: Rgba =
      theme.frame === "brick" ? { ...fg, a: 0.85 } : theme.prefers === "light" ? { r: 0x17, g: 0x17, b: 0x16, a: 0.85 } : { r: 255, g: 255, b: 255, a: 0.85 };
    const msize = Math.min(p * 0.4, 22);
    const tsize = msize * 0.62;
    const tw = interWidth("brickkit.dev", tsize, 0);
    const center = h - p / 2;
    const tx = w - p - tw;
    const lx = tx - 8 - msize;
    s += `<g transform="translate(${n(lx)} ${n(center - msize / 2)}) scale(${msize / 1254})" ${fill(mark)}>${LOGO.map((d) => `<path d="${d}"/>`).join("")}</g>`;
    s += `<text x="${n(tx)}" y="${n(center + interMetrics(tsize).cap / 2)}" ${inter} font-size="${tsize}" ${fill(mark)}>brickkit.dev</text>`;
  }
  s += "</svg>";
  // Fonts a look's text shapes draw with are named in the SVG.
  for (const f of FONTS) if (s.includes(family(f))) used.add(f);

  const accent = themeColor(theme, dark, "--brick-dither") ?? themeColor(theme, dark, "--brick-accent") ?? fg;
  return {
    svg: s, w, h, fonts: [...used],
    dither: o.background && look.background === "dither" ? { bg: themeColor(theme, dark, "--brick-background") ?? fg, accent } : null,
    code: { x: codeX, y: wy + st.bar + st.padTop, w: Math.max(cols, 1) * adv, h: rows.length * st.line, size, line: st.line, font, color: fg, accent },
  };
}

function parseBg(c: string): Rgba {
  const r = parseColor(c);
  if (!r) throw new Error(`bad theme background "${c}"`);
  return r;
}
