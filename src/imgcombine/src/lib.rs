//! Image loading, joining and saving shared by `imgcombine` and `spreadfind`.

use std::fs::File;
use std::io::BufWriter;
use std::path::{Path, PathBuf};

use clap::ValueEnum;
use image::codecs::jpeg::JpegEncoder;
use image::imageops::{self, FilterType};
use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};

/// Where to place the shorter image vertically.
#[derive(Clone, Copy, Debug, PartialEq, ValueEnum)]
pub enum Align {
    Top,
    Center,
    Bottom,
}

/// Whether to resize one image so both have the same height.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Scale {
    /// Keep both sizes; pad the shorter image with fill.
    None,
    /// Scale the taller image down to the shorter one's height.
    Down,
    /// Scale the shorter image up to the taller one's height.
    Up,
}

pub const TRANSPARENT: Rgba<u8> = Rgba([0, 0, 0, 0]);
pub const WHITE: Rgba<u8> = Rgba([255, 255, 255, 255]);

/// Parses `#RGB`, `#RGBA`, `#RRGGBB`, `#RRGGBBAA` (the `#` is optional, since
/// an unquoted `#` starts a comment in bash) or a handful of colour names.
pub fn parse_color(s: &str) -> Result<Rgba<u8>, String> {
    let named = match s.to_ascii_lowercase().as_str() {
        "transparent" | "none" => Some(TRANSPARENT),
        "white" => Some(WHITE),
        "black" => Some(Rgba([0, 0, 0, 255])),
        "red" => Some(Rgba([255, 0, 0, 255])),
        "green" => Some(Rgba([0, 255, 0, 255])),
        "blue" => Some(Rgba([0, 0, 255, 255])),
        "gray" | "grey" => Some(Rgba([128, 128, 128, 255])),
        _ => None,
    };
    if let Some(color) = named {
        return Ok(color);
    }

    let hex = s.strip_prefix('#').unwrap_or(s);
    let invalid = || {
        format!("invalid colour '{s}': use #RGB, #RGBA, #RRGGBB, #RRGGBBAA, or a name like white")
    };
    if !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(invalid());
    }
    let digits: Vec<u8> = hex.chars().map(|c| c.to_digit(16).unwrap() as u8).collect();
    let channels: Vec<u8> = match digits.len() {
        // Short form: each digit is doubled, so #F80 == #FF8800.
        3 | 4 => digits.iter().map(|d| d * 17).collect(),
        6 | 8 => digits.chunks(2).map(|p| p[0] * 16 + p[1]).collect(),
        _ => return Err(invalid()),
    };
    let alpha = channels.get(3).copied().unwrap_or(255);
    Ok(Rgba([channels[0], channels[1], channels[2], alpha]))
}

/// Resizes `img` to `height`, keeping its aspect ratio.
fn resize_to_height(img: &DynamicImage, height: u32) -> DynamicImage {
    if img.height() == height {
        return img.clone();
    }
    let width = (img.width() as f64 * height as f64 / img.height() as f64).round() as u32;
    img.resize_exact(width.max(1), height, FilterType::Lanczos3)
}

/// Places `left` and `right` side by side on a canvas of `fill`.
pub fn combine(
    left: &DynamicImage,
    right: &DynamicImage,
    scale: Scale,
    align: Align,
    gap: u32,
    fill: Rgba<u8>,
) -> RgbaImage {
    let (left, right) = match scale {
        Scale::None => (left.clone(), right.clone()),
        Scale::Down | Scale::Up => {
            let target = if scale == Scale::Down {
                left.height().min(right.height())
            } else {
                left.height().max(right.height())
            };
            (
                resize_to_height(left, target),
                resize_to_height(right, target),
            )
        }
    };

    let height = left.height().max(right.height());
    let width = left.width() + gap + right.width();
    let mut canvas = RgbaImage::from_pixel(width, height, fill);

    let y_for = |h: u32| -> i64 {
        match align {
            Align::Top => 0,
            Align::Center => ((height - h) / 2) as i64,
            Align::Bottom => (height - h) as i64,
        }
    };
    imageops::overlay(&mut canvas, &left.to_rgba8(), 0, y_for(left.height()));
    imageops::overlay(
        &mut canvas,
        &right.to_rgba8(),
        (left.width() + gap) as i64,
        y_for(right.height()),
    );
    canvas
}

/// `<left-stem>_<right-stem>.<left-ext>`, next to the left image.
pub fn default_output(left: &Path, right: &Path) -> PathBuf {
    let stem = |p: &Path| {
        p.file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "image".into())
    };
    let ext = left
        .extension()
        .map(|e| e.to_string_lossy().into_owned())
        .unwrap_or_else(|| "png".into());
    left.with_file_name(format!("{}_{}.{ext}", stem(left), stem(right)))
}

fn supports_alpha(format: ImageFormat) -> bool {
    !matches!(format, ImageFormat::Jpeg)
}

/// Writes `canvas` to `path` as `format`. Formats without transparency, and
/// fully opaque images, are written as RGB, flattened onto white.
pub fn save(
    canvas: RgbaImage,
    path: &Path,
    format: ImageFormat,
    quality: u8,
) -> Result<(), String> {
    let fail = |e: &dyn std::fmt::Display| format!("failed to write {}: {e}", path.display());

    let opaque = canvas.pixels().all(|p| p[3] == 255);
    if !supports_alpha(format) || opaque {
        // Flatten any transparency onto white, then drop the alpha channel
        // (smaller files, and the only option for JPEG).
        let mut flat = RgbaImage::from_pixel(canvas.width(), canvas.height(), WHITE);
        imageops::overlay(&mut flat, &canvas, 0, 0);
        let rgb = DynamicImage::ImageRgba8(flat).to_rgb8();
        if format == ImageFormat::Jpeg {
            let file = File::create(path).map_err(|e| fail(&e))?;
            JpegEncoder::new_with_quality(BufWriter::new(file), quality)
                .encode_image(&rgb)
                .map_err(|e| fail(&e))
        } else {
            rgb.save_with_format(path, format).map_err(|e| fail(&e))
        }
    } else {
        canvas.save_with_format(path, format).map_err(|e| fail(&e))
    }
}

/// Reads an image, recognising its format by content rather than extension.
pub fn load(path: &Path) -> Result<DynamicImage, String> {
    image::ImageReader::open(path)
        .and_then(|r| r.with_guessed_format())
        .map_err(|e| format!("failed to read {}: {e}", path.display()))?
        .decode()
        .map_err(|e| format!("failed to decode {}: {e}", path.display()))
}

/// Whether `a` and `b` are the same existing file.
pub fn same_file(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

/// The output format for `path`, from its extension, if it's one we write.
pub fn output_format(path: &Path) -> Result<ImageFormat, String> {
    let format = ImageFormat::from_path(path).map_err(|_| {
        format!(
            "can't tell the output format from '{}': use an extension like .png or .jpg",
            path.display()
        )
    })?;
    let supported = matches!(
        format,
        ImageFormat::Png
            | ImageFormat::Jpeg
            | ImageFormat::WebP
            | ImageFormat::Gif
            | ImageFormat::Bmp
    );
    if !supported || !format.writing_enabled() {
        return Err(format!(
            "unsupported output format {format:?}: use .png, .jpg, .webp, .gif or .bmp"
        ));
    }
    Ok(format)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid(w: u32, h: u32, color: Rgba<u8>) -> DynamicImage {
        DynamicImage::ImageRgba8(RgbaImage::from_pixel(w, h, color))
    }

    const RED: Rgba<u8> = Rgba([255, 0, 0, 255]);
    const BLUE: Rgba<u8> = Rgba([0, 0, 255, 255]);

    #[test]
    fn parses_hex_colours() {
        assert_eq!(parse_color("#FFFFFF"), Ok(WHITE));
        assert_eq!(parse_color("ffffff"), Ok(WHITE));
        assert_eq!(parse_color("#fff"), Ok(WHITE));
        assert_eq!(parse_color("#F80"), Ok(Rgba([255, 136, 0, 255])));
        assert_eq!(parse_color("#11223344"), Ok(Rgba([0x11, 0x22, 0x33, 0x44])));
        assert_eq!(parse_color("#0008"), Ok(Rgba([0, 0, 0, 136])));
    }

    #[test]
    fn parses_named_colours() {
        assert_eq!(parse_color("White"), Ok(WHITE));
        assert_eq!(parse_color("transparent"), Ok(TRANSPARENT));
    }

    #[test]
    fn rejects_bad_colours() {
        assert!(parse_color("#12345").is_err());
        assert!(parse_color("#GGGGGG").is_err());
        assert!(parse_color("").is_err());
        assert!(parse_color("#").is_err());
        assert!(parse_color("#ééé").is_err());
    }

    #[test]
    fn pads_shorter_image_with_fill() {
        let out = combine(
            &solid(10, 20, RED),
            &solid(5, 10, BLUE),
            Scale::None,
            Align::Center,
            0,
            WHITE,
        );
        assert_eq!(out.dimensions(), (15, 20));
        assert_eq!(*out.get_pixel(12, 0), WHITE);
        assert_eq!(*out.get_pixel(12, 4), WHITE);
        assert_eq!(*out.get_pixel(12, 5), BLUE);
        assert_eq!(*out.get_pixel(12, 14), BLUE);
        assert_eq!(*out.get_pixel(12, 15), WHITE);
        assert_eq!(*out.get_pixel(0, 0), RED);
    }

    #[test]
    fn aligns_top_and_bottom() {
        let top = combine(
            &solid(4, 4, RED),
            &solid(4, 2, BLUE),
            Scale::None,
            Align::Top,
            0,
            WHITE,
        );
        assert_eq!(*top.get_pixel(4, 0), BLUE);
        assert_eq!(*top.get_pixel(4, 3), WHITE);

        let bottom = combine(
            &solid(4, 2, RED),
            &solid(4, 4, BLUE),
            Scale::None,
            Align::Bottom,
            0,
            WHITE,
        );
        assert_eq!(*bottom.get_pixel(0, 0), WHITE);
        assert_eq!(*bottom.get_pixel(0, 3), RED);
    }

    #[test]
    fn scale_down_shrinks_taller_image() {
        let out = combine(
            &solid(100, 200, RED),
            &solid(30, 50, BLUE),
            Scale::Down,
            Align::Center,
            0,
            WHITE,
        );
        // 100x200 -> 25x50
        assert_eq!(out.dimensions(), (25 + 30, 50));
        assert!(out.pixels().all(|p| *p != WHITE));
    }

    #[test]
    fn scale_up_grows_shorter_image() {
        let out = combine(
            &solid(100, 200, RED),
            &solid(30, 50, BLUE),
            Scale::Up,
            Align::Center,
            0,
            WHITE,
        );
        // 30x50 -> 120x200
        assert_eq!(out.dimensions(), (100 + 120, 200));
    }

    #[test]
    fn gap_is_filled() {
        let out = combine(
            &solid(2, 2, RED),
            &solid(2, 2, BLUE),
            Scale::None,
            Align::Center,
            3,
            WHITE,
        );
        assert_eq!(out.dimensions(), (7, 2));
        assert_eq!(*out.get_pixel(1, 0), RED);
        assert_eq!(*out.get_pixel(2, 0), WHITE);
        assert_eq!(*out.get_pixel(4, 1), WHITE);
        assert_eq!(*out.get_pixel(5, 0), BLUE);
    }

    #[test]
    fn default_output_sits_next_to_left_image() {
        assert_eq!(
            default_output(Path::new("pics/a.jpg"), Path::new("other/b.png")),
            PathBuf::from("pics/a_b.jpg")
        );
    }

    #[test]
    fn output_format_comes_from_extension() {
        assert_eq!(output_format(Path::new("a.JPG")), Ok(ImageFormat::Jpeg));
        assert_eq!(output_format(Path::new("a.png")), Ok(ImageFormat::Png));
        assert!(output_format(Path::new("a")).is_err());
        assert!(output_format(Path::new("a.tiff")).is_err());
    }
}
