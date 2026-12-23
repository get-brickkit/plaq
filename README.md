# plaq

Render code to a PNG for posts and docs, in Brick's brand style or any [ray.so](https://ray.so) theme. One Rust binary with the fonts and themes inside: no browser, no network, about 0.05 s an image.

![The brick theme](assets/examples/brick.png)

## Install

```sh
cargo install --git https://github.com/get-brickkit/plaq
```

The build needs a C compiler, for the Oniguruma regex library.

## Use

```sh
plaq orders.ts -o ship.png                  # file name becomes the window title
pbpaste | plaq - -l ts -t orders.ts         # read stdin
plaq orders.ts --theme candy --light -p 32  # any ray.so theme, mode and padding
plaq orders.ts -n --highlight 9-10          # line numbers, highlighted lines
plaq --md thread.md -o out/                 # every fenced block: out/01.png, 02.png, ...
```

In `--md` mode a block sets its own title and highlighted lines:

````md
```ts title=billing.ts highlight=2
export const charge = billing.action({
  rateLimit: { per: "ip", max: 5, windowMs: 60_000 },
})
```
````

| Option | Values | Default |
| --- | --- | --- |
| `--theme` | `plaq --themes` lists 34 | `brick` |
| `--dark`, `--light` | color mode, when the theme has both | theme's own |
| `-p`, `--padding` | `16`, `32`, `64`, `128` | `64` |
| `--no-bg` | transparent background | off |
| `--no-ligatures` | draw `=>`, `===` and the like as separate characters; only Fira Code, JetBrains Mono and Commit Mono have ligatures | ligatures on |
| `-n`, `--line-numbers`, `--no-line-numbers` | show or hide; some partner themes show them by default | theme's own |
| `--highlight` | `2,5-7` | none |
| `--font` | `plaq --fonts` lists 9 | theme's own, else JetBrains Mono |
| `--scale` | pixel ratio, up to 4 | `2` |
| `-t`, `--title` | window title | file name |
| `-l`, `--lang` | a language name or extension: `ts`, `tsx`, `bash`, `rust`, ... | from the extension, else `ts` |

## Themes

- **Brand:** `brick`, the code window from brickkit.dev's docs (square corners, a title bar with the file name, Geist Mono, and the docs' ink, muted and brick-accent colors) on the home page hero's dithered glow, in dark or light. It puts the Brick logo and `brickkit.dev` in the corner when the padding is 32 or more. Use `-p 128` to show more of the dither.
- **ray.so:** all 33 public themes, with their syntax colors, backgrounds and fonts. Partner themes (Vercel, Supabase, Stripe and others) draw their own frames, ported from ray.so's CSS: gridlines, brackets, glows, patterns and headers. Bitmap, Noir and Ice use ray.so's image and dot backgrounds.

![The candy theme](assets/examples/candy.png)

## Your own theme

`--theme` also takes the path of a JSON file. The file may extend a built-in theme and override any of its fields: the background colors, the font, and single syntax colors for `dark` or `light`. Fields you leave out stay as they are.

```json
{
  "extends": "candy",
  "background": { "to": "#102030" },
  "syntax": { "dark": { "--ray-foreground": "#e6e6e6" } },
  "look": { "window": { "radius": 6 }, "bar": { "dots": { "r": 0 } } }
}
```

The optional `look` is the window's design, in the format of the files in `looks/`. A look can `extends` any built-in look (a file of `looks/`, such as `rayso`, `brick` or `vercel`); without it, the look builds on the one the theme already has, or on `rayso`. Objects merge key by key and arrays replace. A look sets `background`, `window`, `bar`, `title`, `label`, `code` and `colors`, and lists `under` and `over` shapes (`rect`, `circle`, `path`, `image`, `text` and `group`) that are drawn below the window and above everything. `looks/FORMAT.md` is the full reference. Numbers in a shape are a number or an expression such as `max(1200, win_w + 300)`. Look at `looks/vercel.json` for an example. A mistake names the file and the expression.

Every look is data: `rayso` is the default window of the ray.so themes, and each partner theme has a file of its own in `looks/`.

## Config file

plaq reads the first of `./plaq.json`, `$XDG_CONFIG_HOME/plaq/config.json` and `~/.config/plaq/config.json`. Its fields are the flags: `theme` (an id, or a theme file path that starts from the config file's folder), `dark`, `light`, `padding`, `font`, `line_numbers`, `ligatures` (`false` is `--no-ligatures`), `scale` and `background` (`false` is `--no-bg`). A flag on the command line overrides the file.

```json
{ "theme": "themes/mine.json", "padding": 32, "line_numbers": true }
```

## Differences from ray.so

- Themes that use Söhne Mono (commercial) get JetBrains Mono.
- ray.so caps the window's width and wraps long lines; plaq widens the window to the longest line.
- Cloudflare, Trigger.dev and Browserbase titles use the chosen code font, where ray.so fixes IBM Plex Mono, Geist Mono and Space Mono. OpenAI's highlight dims the other lines but does not grey them.
- No italic comments: only regular and bold weights are built in.
- The grammars come from [bat](https://github.com/sharkdp/bat) through `two-face`, not Shiki, so a few tokens color differently (property access such as `.status`, for one).
- Every character takes one cell, so CJK and emoji overlap their neighbors.

## How it works

[syntect](https://github.com/trishume/syntect) tokenizes the code with TextMate grammars. Each theme becomes a syntect theme through ray.so's own scope-to-color rules (`data/rayso-scopes.json`), so a keyword gets the color ray.so gives keywords. The window is laid out as SVG, with ray.so's sizes and a look read from `looks/*.json`, and [resvg](https://github.com/linebender/resvg) turns it into pixels. The dither and the box-shadows are painted directly (`src/backdrop.rs`). Text is drawn as glyph outlines read with `skrifa`, one glyph per cell on the monospace grid. Lines are shaped with `calt` and `liga`, so `=>` and `===` join in fonts that have ligatures; `--no-ligatures` keeps one glyph per character, as ray.so shows it.

## Develop

```sh
cargo test
cargo run --release -- some-file.ts -o out.png
```

## License

MIT. The theme data, scope rules, frame designs and background art come from [ray.so](https://github.com/raycast/ray-so) (MIT, Raycast); see `LICENSE`. The fonts are under the SIL Open Font License; see `fonts/README.md`.
