use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::error::ErrorKind;
use clap::{CommandFactory, Parser};
use image::Rgba;
use imgcombine::{
    Align, Scale, TRANSPARENT, combine, default_output, load, output_format, parse_color,
    same_file, save,
};

/// Combines two images side by side, matching them up along their height.
/// When the heights differ, the shorter image is aligned with --align and the
/// space above/below it is filled with --fill, unless --scale-down or
/// --scale-up resizes one image so both have the same height.
///
/// Images can be given as positional arguments (`imgcombine a.png b.png`),
/// with -l/-r, or mixed: positionals fill whichever side has no flag.
#[derive(Parser)]
#[command(about = "Combines two images side by side", long_about = None)]
struct Args {
    /// Image to place on the left (or use -l)
    #[arg(value_name = "LEFT")]
    left_pos: Option<PathBuf>,

    /// Image to place on the right (or use -r)
    #[arg(value_name = "RIGHT")]
    right_pos: Option<PathBuf>,

    /// Image to place on the left
    #[arg(short, long)]
    left: Option<PathBuf>,

    /// Image to place on the right
    #[arg(short, long)]
    right: Option<PathBuf>,

    /// Output file; the format comes from its extension (default: <left>_<right>.<left's extension> next to the left image)
    #[arg(short, long)]
    output: Option<PathBuf>,

    /// Colour for empty space: #RGB, #RRGGBB, #RRGGBBAA, or a name like white, black, transparent [default: transparent, or white for formats without transparency like JPEG]
    #[arg(short, long, value_parser = parse_color)]
    fill: Option<Rgba<u8>>,

    /// Scale the taller image down to the shorter image's height
    #[arg(short, long, conflicts_with = "scale_up")]
    scale_down: bool,

    /// Scale the shorter image up to the taller image's height
    #[arg(short = 'u', long)]
    scale_up: bool,

    /// Where to place the shorter image vertically
    #[arg(short, long, value_enum, default_value_t = Align::Center)]
    align: Align,

    /// Pixels of fill between the two images
    #[arg(short, long, default_value_t = 0)]
    gap: u32,

    /// JPEG quality, 1-100
    #[arg(short, long, default_value_t = 90, value_parser = clap::value_parser!(u8).range(1..=100))]
    quality: u8,
}

/// Works out the left and right images from -l/-r and the positional
/// arguments: positionals go, in order, to whichever sides have no flag.
fn resolve_images(
    left: Option<PathBuf>,
    right: Option<PathBuf>,
    positional: impl IntoIterator<Item = PathBuf>,
) -> Result<(PathBuf, PathBuf), (ErrorKind, String)> {
    let mut positional = positional.into_iter();
    let left = left.or_else(|| positional.next());
    let right = right.or_else(|| positional.next());
    if let Some(extra) = positional.next() {
        return Err((
            ErrorKind::TooManyValues,
            format!(
                "unexpected extra image '{}': only two images can be combined",
                extra.display()
            ),
        ));
    }
    match (left, right) {
        (Some(l), Some(r)) => Ok((l, r)),
        (None, _) => Err((
            ErrorKind::MissingRequiredArgument,
            "missing the left image: give it as the first argument or with -l".into(),
        )),
        (_, None) => Err((
            ErrorKind::MissingRequiredArgument,
            "missing the right image: give it as the second argument or with -r".into(),
        )),
    }
}

fn combine_files(args: &Args, left_path: &Path, right_path: &Path) -> common::Result {
    let output = args
        .output
        .clone()
        .unwrap_or_else(|| default_output(left_path, right_path));
    let format = output_format(&output)?;
    if same_file(&output, left_path) || same_file(&output, right_path) {
        return Err(format!("refusing to overwrite input image {}", output.display()).into());
    }

    let left = load(left_path)?;
    let right = load(right_path)?;

    let scale = match (args.scale_down, args.scale_up) {
        (true, _) => Scale::Down,
        (_, true) => Scale::Up,
        _ => Scale::None,
    };
    let fill = args.fill.unwrap_or(TRANSPARENT);
    let canvas = combine(&left, &right, scale, args.align, args.gap, fill);
    let (w, h) = canvas.dimensions();
    save(canvas, &output, format, args.quality)?;
    writeln!(io::stdout(), "{} ({w}x{h})", output.display())?;
    Ok(())
}

fn main() -> ExitCode {
    common::run(env!("CARGO_PKG_NAME"), run)
}

fn run() -> common::Result {
    let args = Args::parse();
    let (left, right) = resolve_images(
        args.left.clone(),
        args.right.clone(),
        [args.left_pos.clone(), args.right_pos.clone()]
            .into_iter()
            .flatten(),
    )
    .unwrap_or_else(|(kind, msg)| Args::command().error(kind, msg).exit());
    combine_files(&args, &left, &right)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(s: &str) -> PathBuf {
        PathBuf::from(s)
    }

    #[test]
    fn resolves_positional_flag_and_mixed_images() {
        let ab = Ok((p("a"), p("b")));
        assert_eq!(resolve_images(None, None, [p("a"), p("b")]), ab);
        assert_eq!(resolve_images(Some(p("a")), Some(p("b")), []), ab);
        assert_eq!(resolve_images(Some(p("a")), None, [p("b")]), ab);
        assert_eq!(resolve_images(None, Some(p("b")), [p("a")]), ab);
    }

    #[test]
    fn rejects_missing_or_extra_images() {
        let kind = |r: Result<(PathBuf, PathBuf), (ErrorKind, String)>| r.unwrap_err().0;
        let missing = ErrorKind::MissingRequiredArgument;
        assert_eq!(kind(resolve_images(None, None, [])), missing);
        assert_eq!(kind(resolve_images(None, None, [p("a")])), missing);
        assert_eq!(kind(resolve_images(Some(p("a")), None, [])), missing);
        assert_eq!(
            kind(resolve_images(Some(p("a")), Some(p("b")), [p("c")])),
            ErrorKind::TooManyValues
        );
    }
}
