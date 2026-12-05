use std::path::{Path, PathBuf};
use std::process::Output;

use image::{GenericImageView, Rgba, RgbaImage};
use testutil::Tool;

const IMGCOMBINE: Tool = Tool::new(env!("CARGO_BIN_EXE_imgcombine"));

const RED: Rgba<u8> = Rgba([255, 0, 0, 255]);
const BLUE: Rgba<u8> = Rgba([0, 0, 255, 255]);

fn write_solid(dir: &Path, name: &str, w: u32, h: u32, color: Rgba<u8>) -> PathBuf {
    let path = dir.join(name);
    image::DynamicImage::ImageRgba8(RgbaImage::from_pixel(w, h, color))
        .to_rgb8()
        .save(&path)
        .unwrap();
    path
}

fn run(args: &[&str]) -> Output {
    IMGCOMBINE.run(args)
}

fn s(p: &Path) -> &str {
    p.to_str().unwrap()
}

#[test]
fn combines_with_white_fill_into_png() {
    let dir = tempfile::tempdir().unwrap();
    let l = write_solid(dir.path(), "l.png", 40, 60, RED);
    let r = write_solid(dir.path(), "r.png", 20, 30, BLUE);
    let out = dir.path().join("out.png");

    let res = run(&["-l", s(&l), "-r", s(&r), "-o", s(&out), "--fill", "#FFFFFF"]);
    assert!(
        res.status.success(),
        "{}",
        String::from_utf8_lossy(&res.stderr)
    );
    assert!(String::from_utf8_lossy(&res.stdout).contains("(60x60)"));

    let img = image::open(&out).unwrap().to_rgba8();
    assert_eq!(img.dimensions(), (60, 60));
    assert_eq!(*img.get_pixel(50, 0), Rgba([255, 255, 255, 255]));
    assert_eq!(*img.get_pixel(50, 30), BLUE);
    assert_eq!(*img.get_pixel(10, 0), RED);
}

#[test]
fn default_fill_is_transparent_for_png() {
    let dir = tempfile::tempdir().unwrap();
    let l = write_solid(dir.path(), "l.png", 10, 20, RED);
    let r = write_solid(dir.path(), "r.png", 10, 10, BLUE);
    let out = dir.path().join("out.png");

    assert!(
        run(&["-l", s(&l), "-r", s(&r), "-o", s(&out)])
            .status
            .success()
    );
    let img = image::open(&out).unwrap().to_rgba8();
    assert_eq!(img.get_pixel(15, 0)[3], 0);
}

#[test]
fn scale_down_to_jpeg_with_default_name() {
    let dir = tempfile::tempdir().unwrap();
    let l = write_solid(dir.path(), "left.jpg", 200, 400, RED);
    let r = write_solid(dir.path(), "right.jpg", 50, 100, BLUE);

    let res = run(&["-l", s(&l), "-r", s(&r), "--scale-down"]);
    assert!(
        res.status.success(),
        "{}",
        String::from_utf8_lossy(&res.stderr)
    );

    let img = image::open(dir.path().join("left_right.jpg")).unwrap();
    assert_eq!(img.dimensions(), (50 + 50, 100));
}

#[test]
fn jpeg_output_flattens_transparent_fill_to_white() {
    let dir = tempfile::tempdir().unwrap();
    let l = write_solid(dir.path(), "l.png", 32, 64, RED);
    let r = write_solid(dir.path(), "r.png", 32, 16, BLUE);
    let out = dir.path().join("out.jpg");

    assert!(
        run(&["-l", s(&l), "-r", s(&r), "-o", s(&out), "--align", "bottom"])
            .status
            .success()
    );
    let img = image::open(&out).unwrap().to_rgb8();
    let p = img.get_pixel(48, 4);
    assert!(p.0.iter().all(|&c| c > 240), "expected white, got {p:?}");
}

#[test]
fn rejects_bad_colour_and_conflicting_scales() {
    let dir = tempfile::tempdir().unwrap();
    let l = write_solid(dir.path(), "l.png", 4, 4, RED);
    let r = write_solid(dir.path(), "r.png", 4, 4, BLUE);

    let res = run(&["-l", s(&l), "-r", s(&r), "--fill", "#12"]);
    assert!(!res.status.success());
    assert!(String::from_utf8_lossy(&res.stderr).contains("invalid colour"));

    let res = run(&["-l", s(&l), "-r", s(&r), "--scale-down", "--scale-up"]);
    assert!(!res.status.success());
}

#[test]
fn refuses_to_overwrite_an_input() {
    let dir = tempfile::tempdir().unwrap();
    let l = write_solid(dir.path(), "l.png", 4, 4, RED);
    let r = write_solid(dir.path(), "r.png", 4, 4, BLUE);

    let res = run(&["-l", s(&l), "-r", s(&r), "-o", s(&l)]);
    assert!(!res.status.success());
    assert!(String::from_utf8_lossy(&res.stderr).contains("refusing to overwrite"));
    assert_eq!(image::open(&l).unwrap().dimensions(), (4, 4));
}

#[test]
fn reports_missing_input() {
    let dir = tempfile::tempdir().unwrap();
    let r = write_solid(dir.path(), "r.png", 4, 4, BLUE);
    let missing = dir.path().join("nope.png");

    let res = run(&[
        "-l",
        s(&missing),
        "-r",
        s(&r),
        "-o",
        s(&dir.path().join("o.png")),
    ]);
    assert!(!res.status.success());
    assert!(String::from_utf8_lossy(&res.stderr).contains("failed to read"));
}

#[test]
fn accepts_positional_flag_and_mixed_images() {
    let dir = tempfile::tempdir().unwrap();
    let l = write_solid(dir.path(), "l.png", 10, 10, RED);
    let r = write_solid(dir.path(), "r.png", 6, 10, BLUE);
    let out = dir.path().join("out.png");

    let forms: [Vec<&str>; 4] = [
        vec![s(&l), s(&r)],
        vec!["-l", s(&l), "-r", s(&r)],
        vec!["-l", s(&l), s(&r)],
        vec!["-r", s(&r), s(&l)],
    ];
    for form in forms {
        let mut args = form.clone();
        args.extend(["-o", s(&out)]);
        let res = run(&args);
        assert!(
            res.status.success(),
            "{form:?}: {}",
            String::from_utf8_lossy(&res.stderr)
        );
        let img = image::open(&out).unwrap().to_rgba8();
        assert_eq!(img.dimensions(), (16, 10), "{form:?}");
        assert_eq!(*img.get_pixel(0, 0), RED, "{form:?}");
        assert_eq!(*img.get_pixel(15, 0), BLUE, "{form:?}");
    }
}

#[test]
fn rejects_missing_or_extra_images() {
    let dir = tempfile::tempdir().unwrap();
    let l = write_solid(dir.path(), "l.png", 4, 4, RED);
    let r = write_solid(dir.path(), "r.png", 4, 4, BLUE);

    let res = run(&[s(&l)]);
    assert!(!res.status.success());
    assert!(String::from_utf8_lossy(&res.stderr).contains("missing the right image"));

    let res = run(&["-r", s(&r)]);
    assert!(!res.status.success());
    assert!(String::from_utf8_lossy(&res.stderr).contains("missing the left image"));

    let res = run(&["-l", s(&l), "-r", s(&r), s(&l)]);
    assert!(!res.status.success());
    assert!(String::from_utf8_lossy(&res.stderr).contains("unexpected extra image"));
}
