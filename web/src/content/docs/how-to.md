# How-to guides

## Install the CLI

Install plaq with Cargo. You need a Rust toolchain from [rustup.rs](https://rustup.rs).

```sh
cargo install --git https://github.com/get-brickkit/plaq
```

The build needs a C compiler, for the Oniguruma regex library.

Cargo builds one binary with the fonts, themes and looks inside. Prebuilt binaries are not published yet.

Check the install.

```sh
plaq --version
```

## Render a file

Run plaq with the path of a code file. The file name becomes the window title.

```sh
plaq orders.ts -o ship.png
```

![The default Brick theme](/docs/quick-start.png)

If you have no file, read from stdin with `-`. Pass the title and the language yourself, because stdin has no file name.

```sh
pbpaste | plaq - -l ts -t orders.ts -o ship.png
```

To change the look, add a theme, a mode, or the padding. This command uses the Candy theme in light mode with 32 pixels of padding.

```sh
plaq orders.ts --theme candy --light -p 32
```

## Render every code block of a markdown file

Pass the file to `--md` and a folder to `-o`. plaq writes `01.png`, `02.png` and so on, one image per fenced code block.

```sh
plaq --md thread.md -o out/
```

To set a block's title or highlighted lines, add attributes to its opening fence.

````md
```ts title=billing.ts highlight=2
export const charge = billing.action({
	rateLimit: { per: "ip", max: 5, windowMs: 60_000 },
})
```
````

Every other option, such as `--theme` and `-p`, applies to all blocks. The [fence attributes](/docs/cli-reference#fence-attributes) are in the reference.

## Make images for an X thread

Write the thread in markdown with one fenced block for each post. Then render the file.

```sh
plaq --md thread.md --theme brick -p 64 -o thread/
```

![The first image of the thread](/docs/thread/01.png)

## Make an image for light documentation pages

Use `--light` with a small padding.

```sh
plaq orders.ts --theme brick --light -p 32 -o docs/orders.png
```

![Brick in light mode](/docs/light.png)

## Make an image with a transparent background

Add `--no-bg`. plaq leaves out the background and its shadow, so the window sits on your page.

```sh
plaq orders.ts --theme vercel --no-bg -p 16 -o orders.png
```

![A window with no background](/docs/transparent.png)

## Highlight lines and show line numbers

Add `-n` for line numbers and `--highlight` for the lines. This command highlights lines 6 and 7.

```sh
plaq orders.ts --theme candy -n --highlight 6-7
```

![Lines 6 and 7 highlighted](/docs/highlight.png)

## Make your own theme in a file

1. Create a JSON file. Name the built-in theme to start from in `extends`, then list only the fields you change.

	```json
	{
		"extends": "candy",
		"name": "Dusk",
		"background": { "from": "#1b1535", "to": "#4b2a6b" },
		"syntax": { "dark": { "--ray-token-keyword": "#ffb86b" } },
		"look": { "window": { "radius": 6 } }
	}
	```

2. Pass the file to `--theme`.

	```sh
	plaq orders.ts --theme mine.json
	```

![A theme file in use](/docs/own-theme.png)

The [theme file fields](/docs/cli-reference#theme-file-fields) are in the reference. To change the window itself, put a look under `look`. The [look format](/docs/look-format) describes it.

## Make a theme in the web app

1. Open the theme list and choose **New theme**. To start from an existing theme, select it and click the pencil button.
2. Change the name, the base theme, the window, the background, the font and the syntax colors. The image updates as you type.
3. Click **Save**. The browser keeps the theme.
4. To use the theme in the CLI, click **Export JSON**. Pass the file to `plaq --theme`.

To bring a theme file into the app, click **Import file** in the editor.

## Set defaults with a config file

1. Create `plaq.json` in the folder where you run plaq. You can also use `~/.config/plaq/config.json`.
2. Add the options you want as defaults.

	```json
	{ "theme": "themes/mine.json", "padding": 32, "line_numbers": true }
	```

A flag on the command line overrides the file. The [config file fields](/docs/cli-reference#config-file-fields) are in the reference.
