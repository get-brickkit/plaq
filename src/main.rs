mod backdrop;
mod color;
mod config;
mod expr;
mod fonts;
mod frames;
mod looks;
mod render;
mod theme;

use clap::{CommandFactory, Parser};
use std::io::{IsTerminal, Read};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

/// Render code to a PNG, in Brick's brand style or any ray.so theme.
#[derive(Parser)]
#[command(name = "plaq", version, after_help = "In --md mode a block may set its own title and highlight:\n  ```ts title=orders.ts highlight=3-4")]
struct Cli {
    /// Code file, or - for stdin.
    input: Option<PathBuf>,
    /// Render every fenced code block of a markdown file, to <out>/01.png, 02.png, ...
    #[arg(long, value_name = "FILE", conflicts_with = "input")]
    md: Option<PathBuf>,
    /// Output file, or folder with --md [default: code.png, or .]
    #[arg(short, long)]
    out: Option<PathBuf>,
    /// Window title [default: the file name]
    #[arg(short, long)]
    title: Option<String>,
    /// Language: a name or extension such as ts, tsx, bash, rust [default: from the extension, else ts]
    #[arg(short, long)]
    lang: Option<String>,
    /// Theme id (see --themes) or the path of a theme file ending in .json [default: brick]
    #[arg(long)]
    theme: Option<String>,
    /// Dark mode, when the theme has both.
    #[arg(long, conflicts_with = "light")]
    dark: bool,
    /// Light mode, when the theme has both.
    #[arg(long)]
    light: bool,
    /// Padding around the window: 16, 32, 64 or 128 [default: 64]
    #[arg(short, long, value_parser = padding)]
    padding: Option<u32>,
    /// Transparent background.
    #[arg(long)]
    no_bg: bool,
    /// Show line numbers.
    #[arg(short = 'n', long, conflicts_with = "no_line_numbers")]
    line_numbers: bool,
    /// Hide line numbers, for the ray.so partner themes that show them.
    #[arg(long)]
    no_line_numbers: bool,
    /// Draw `=>`, `===` and the like as separate characters, even in fonts with ligatures.
    #[arg(long)]
    no_ligatures: bool,
    /// Highlight lines, e.g. 2,5-7.
    #[arg(long, value_parser = render::parse_ranges)]
    highlight: Option<Ranges>,
    /// Font id, see --fonts [default: the theme's, else jetbrains-mono]
    #[arg(long)]
    font: Option<String>,
    /// Pixel ratio, up to 4 [default: 2]
    #[arg(long, value_parser = scale)]
    scale: Option<f32>,
    /// List themes.
    #[arg(long)]
    themes: bool,
    /// List fonts.
    #[arg(long)]
    fonts: bool,
}

type Ranges = Vec<(usize, usize)>;

fn padding(s: &str) -> Result<u32, String> {
    check_padding(s.parse().map_err(|_| "must be a number")?)
}

fn check_padding(p: u32) -> Result<u32, String> {
    Some(p).filter(|p| render::PADDINGS.contains(p)).ok_or_else(|| format!("must be one of {:?}", render::PADDINGS))
}

fn scale(s: &str) -> Result<f32, String> {
    check_scale(s.parse().map_err(|_| "must be a number")?)
}

fn check_scale(v: f32) -> Result<f32, String> {
    Some(v).filter(|v| *v > 0.0 && *v <= 4.0).ok_or_else(|| "must be above 0 and at most 4".into())
}

fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("plaq: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run(cli: Cli) -> Result<(), String> {
    if cli.themes {
        for t in theme::THEMES.iter() {
            let kind = if t.watermark { "brand" } else if t.partner { "ray.so partner" } else { "ray.so" };
            println!("{:<16} {:<14} {:<10} {kind}", t.id, t.name, t.modes());
        }
        return Ok(());
    }
    if cli.fonts {
        fonts::FONTS.iter().for_each(|f| println!("{}", f.id));
        return Ok(());
    }

    // With nothing to read, show the help instead of waiting on a terminal.
    if cli.md.is_none() && cli.input.is_none() && std::io::stdin().is_terminal() {
        Cli::command().print_help().map_err(|e| e.to_string())?;
        return Ok(());
    }

    let (cfg, cfg_dir) = config::load()?.unwrap_or_default();
    let cfg_err = |k: &str, e: String| format!("config: \"{k}\" {e}");
    let theme = match (&cli.theme, &cfg.theme) {
        (Some(t), _) => theme::load(t, Path::new(".")),
        (None, Some(t)) => theme::load(t, &cfg_dir),
        (None, None) => theme::load("brick", Path::new(".")),
    }?;
    let font = cli.font.as_ref().or(cfg.font.as_ref());
    if let Some(f) = font {
        fonts::find(f).ok_or_else(|| format!("unknown font \"{f}\", run plaq --fonts"))?;
    }
    let padding = cfg.padding.map(check_padding).transpose().map_err(|e| cfg_err("padding", e))?;
    let scale = cfg.scale.map(check_scale).transpose().map_err(|e| cfg_err("scale", e))?;
    let (padding, scale) = (cli.padding.or(padding).unwrap_or(64), cli.scale.or(scale).unwrap_or(2.0));
    if cfg.dark == Some(true) && cfg.light == Some(true) {
        return Err(cfg_err("dark", "and \"light\" are both true".into()));
    }
    let dark = if cli.dark {
        Some(true)
    } else if cli.light {
        Some(false)
    } else if cfg.dark == Some(true) {
        Some(true)
    } else if cfg.light == Some(true) {
        Some(false)
    } else {
        None
    };
    let background = !cli.no_bg && cfg.background.unwrap_or(true);
    let ligatures = !cli.no_ligatures && cfg.ligatures.unwrap_or(true);
    let line_numbers = if cli.line_numbers {
        Some(true)
    } else if cli.no_line_numbers {
        Some(false)
    } else {
        cfg.line_numbers
    };
    let lang = |l: &str| render::syntax(l).ok_or_else(|| format!("unknown language \"{l}\""));
    let write = |path: &Path, code: &str, syntax, title: Option<&str>, highlight: &[(usize, usize)]| -> Result<(), String> {
        let png = render::png(&render::Options {
            code,
            syntax,
            theme,
            dark,
            title,
            padding,
            background,
            line_numbers,
            highlight,
            font: font.map(String::as_str),
            scale,
            ligatures,
        })?;
        std::fs::write(path, png).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
        println!("{}", path.display());
        Ok(())
    };

    if let Some(md) = &cli.md {
        let src = std::fs::read_to_string(md).map_err(|e| format!("cannot read {}: {e}", md.display()))?;
        let dir = cli.out.clone().unwrap_or_else(|| ".".into());
        std::fs::create_dir_all(&dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
        let blocks = blocks(&src)?;
        if blocks.is_empty() {
            return Err(format!("no fenced code blocks in {}", md.display()));
        }
        for (i, b) in blocks.iter().enumerate() {
            let highlight = b.highlight.map(render::parse_ranges).transpose()?.unwrap_or_default();
            write(&dir.join(format!("{:02}.png", i + 1)), &b.code, lang(b.lang.unwrap_or("ts"))?, b.title, &highlight)?;
        }
        return Ok(());
    }

    let stdin = cli.input.as_deref().is_none_or(|p| p == Path::new("-"));
    let code = if stdin {
        let mut s = String::new();
        std::io::stdin().read_to_string(&mut s).map_err(|e| format!("cannot read stdin: {e}"))?;
        s
    } else {
        let p = cli.input.as_deref().unwrap();
        std::fs::read_to_string(p).map_err(|e| format!("cannot read {}: {e}", p.display()))?
    };
    let file = cli.input.as_deref().filter(|_| !stdin);
    let ext = file.and_then(|p| p.extension()).and_then(|e| e.to_str());
    let syntax = match (&cli.lang, ext) {
        (Some(l), _) => lang(l)?,
        (None, Some(e)) => render::syntax(e).unwrap_or(lang("ts")?),
        (None, None) => lang("ts")?,
    };
    let title = cli.title.clone().or_else(|| file.and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()));
    let out = cli.out.clone().unwrap_or_else(|| "code.png".into());
    write(&out, &code, syntax, title.as_deref(), cli.highlight.as_deref().unwrap_or_default())
}

struct Block<'a> {
    lang: Option<&'a str>,
    title: Option<&'a str>,
    highlight: Option<&'a str>,
    code: String,
}

/// A line that opens or closes a fence: its backtick count and the text after it.
fn fence(line: &str) -> Option<(usize, &str)> {
    let t = line.trim_start();
    let n = t.chars().take_while(|&c| c == '`').count();
    (n >= 3).then(|| (n, &t[n..]))
}

/// Fenced blocks: a run of three or more backticks with `lang key=value ...`, closed by a run at
/// least as long, as CommonMark has it. An inner ``` inside a ```` block stays code.
fn blocks(src: &str) -> Result<Vec<Block<'_>>, String> {
    let mut out = Vec::new();
    let mut lines = src.lines();
    while let Some(line) = lines.next() {
        let Some((open, info)) = fence(line) else { continue };
        let lang = info.split_whitespace().next().filter(|w| !w.contains('='));
        let attrs: Vec<(&str, &str)> = info.split_whitespace().filter_map(|w| w.split_once('=')).collect();
        let attr = |k: &str| attrs.iter().find(|(key, _)| *key == k).map(|(_, v)| *v);
        let mut code = String::new();
        let mut closed = false;
        for l in lines.by_ref() {
            if fence(l).is_some_and(|(n, rest)| n >= open && rest.trim().is_empty()) {
                closed = true;
                break;
            }
            code.push_str(l);
            code.push('\n');
        }
        if !closed {
            return Err("a fenced code block is not closed".into());
        }
        out.push(Block { lang, title: attr("title"), highlight: attr("highlight"), code });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_read_language_and_attributes() {
        let md = "text\n```ts title=a.ts highlight=2\nconst a = 1;\n```\n\n```c++\nint x;\n```\n```\nplain\n```\n";
        let b = blocks(md).unwrap();
        assert_eq!(b.len(), 3);
        assert_eq!((b[0].lang, b[0].title, b[0].highlight), (Some("ts"), Some("a.ts"), Some("2")));
        assert_eq!(b[0].code, "const a = 1;\n");
        assert_eq!(b[1].lang, Some("c++"));
        assert_eq!(b[2].lang, None);
        assert!(blocks("```ts\nnot closed").is_err());
        let nested = blocks("````md\n```ts\nx\n```\n````\n").unwrap();
        assert_eq!((nested.len(), nested[0].lang, nested[0].code.as_str()), (1, Some("md"), "```ts\nx\n```\n"));
    }
}
