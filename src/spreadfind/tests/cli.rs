//! Runs spreadfind on generated pages: smooth random "scenes" split down the
//! middle make spreads, other scenes make unrelated pages.

use std::path::{Path, PathBuf};

use image::{GenericImageView, GrayImage, Luma};
use testutil::Tool;

const TOOL: Tool = Tool::new(env!("CARGO_BIN_EXE_spreadfind"));
const W: u32 = 300;
const H: u32 = 400;

/// A pseudo-random value in 0..1 for grid point (ix, iy).
fn hash(ix: u32, iy: u32, seed: u32) -> f64 {
    let mut h = ix
        .wrapping_mul(374_761_393)
        .wrapping_add(iy.wrapping_mul(668_265_263))
        .wrapping_add(seed.wrapping_mul(2_246_822_519));
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    (h ^ (h >> 16)) as f64 / u32::MAX as f64
}

/// Smooth random values on a `cell`-pixel grid, blended between points.
fn value_noise(x: u32, y: u32, cell: u32, seed: u32) -> f64 {
    let (ix, iy) = (x / cell, y / cell);
    let ease = |t: f64| t * t * (3.0 - 2.0 * t);
    let fx = ease((x % cell) as f64 / cell as f64);
    let fy = ease((y % cell) as f64 / cell as f64);
    let lerp = |a: f64, b: f64, t: f64| a + (b - a) * t;
    let top = lerp(hash(ix, iy, seed), hash(ix + 1, iy, seed), fx);
    let bottom = lerp(hash(ix, iy + 1, seed), hash(ix + 1, iy + 1, seed), fx);
    lerp(top, bottom, fy)
}

/// A busy scene, defined for any x so it can be split across pages.
fn scene(seed: u32) -> impl Fn(u32, u32) -> u8 {
    move |x, y| {
        let v = 0.65 * value_noise(x, y, 24, seed) + 0.35 * value_noise(x, y, 7, seed + 1000);
        (v * 255.0) as u8
    }
}

/// A plain sky that brightens downwards: nothing at the seam to line up.
fn sky(_x: u32, y: u32) -> u8 {
    (60 + y * 150 / H) as u8
}

/// What goes on one page: a whole scene, or the left or right half of one.
enum Page<F> {
    Whole(F),
    Left(F),
    Right(F),
}

fn write_page<F: Fn(u32, u32) -> u8>(dir: &Path, name: &str, page: Page<F>) {
    let img = match page {
        Page::Whole(f) | Page::Left(f) => GrayImage::from_fn(W, H, |x, y| Luma([f(x, y)])),
        Page::Right(f) => GrayImage::from_fn(W, H, |x, y| Luma([f(x + W, y)])),
    };
    img.save(dir.join(name)).unwrap();
}

/// A right-to-left book: p3|p2 is a busy spread, p6|p5 a plain one (sky),
/// the rest are unrelated pages.
fn rtl_book() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    write_page(d, "p1.png", Page::Whole(scene(11)));
    write_page(d, "p2.png", Page::Right(scene(1)));
    write_page(d, "p3.png", Page::Left(scene(1)));
    write_page(d, "p4.png", Page::Whole(scene(12)));
    write_page(d, "p5.png", Page::Right(sky));
    write_page(d, "p6.png", Page::Left(sky));
    write_page(d, "p7.png", Page::Whole(scene(13)));
    dir
}

fn path(dir: &Path, name: &str) -> String {
    dir.join(name).to_string_lossy().into_owned()
}

fn run(args: &[&str]) -> (String, String) {
    let out = TOOL.run(args);
    assert!(out.status.success(), "{args:?}: {out:?}");
    (
        String::from_utf8(out.stdout).unwrap(),
        String::from_utf8(out.stderr).unwrap(),
    )
}

#[test]
fn finds_a_spread_and_a_possible_match() {
    let book = rtl_book();
    let d = book.path();
    let (stdout, stderr) = run(&[&d.to_string_lossy()]);
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(lines.len(), 2, "{stdout}");
    assert!(
        lines[0].starts_with(&format!(
            "imgcombine {} {}  # spread: edges line up",
            path(d, "p3.png"),
            path(d, "p2.png")
        )),
        "{stdout}"
    );
    // Possible matches are commented out, so `| sh` won't join them.
    assert!(
        lines[1].starts_with(&format!(
            "# imgcombine {} {}  # possible: seam too plain to check",
            path(d, "p6.png"),
            path(d, "p5.png")
        )),
        "{stdout}"
    );
    assert!(
        stderr.contains("1 spread, 1 possible, among 7 pages; reading right to left"),
        "{stderr}"
    );
}

#[test]
fn works_out_left_to_right_books() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    write_page(d, "a.png", Page::Whole(scene(11)));
    write_page(d, "b.png", Page::Left(scene(1)));
    write_page(d, "c.png", Page::Right(scene(1)));
    let (stdout, stderr) = run(&[&d.to_string_lossy()]);
    assert!(
        stdout.starts_with(&format!(
            "imgcombine {} {}  # spread",
            path(d, "b.png"),
            path(d, "c.png")
        )),
        "{stdout}"
    );
    assert!(stderr.contains("reading left to right"), "{stderr}");
}

#[test]
fn all_pairs_finds_halves_that_are_not_neighbours() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    write_page(d, "p1.png", Page::Right(scene(1)));
    write_page(d, "p2.png", Page::Whole(scene(11)));
    write_page(d, "p3.png", Page::Whole(scene(12)));
    write_page(d, "p4.png", Page::Left(scene(1)));
    let dir_arg = d.to_string_lossy();

    let (stdout, _) = run(&[&dir_arg]);
    assert!(stdout.is_empty(), "{stdout}");
    let (stdout, _) = run(&["--all-pairs", &dir_arg]);
    assert!(
        stdout.starts_with(&format!(
            "imgcombine {} {}  # spread",
            path(d, "p4.png"),
            path(d, "p1.png")
        )),
        "{stdout}"
    );
}

#[test]
fn apply_joins_spreads_only_and_skips_them_next_time() {
    let book = rtl_book();
    let d = book.path();
    let dir_arg = d.to_string_lossy();

    let (stdout, stderr) = run(&["--apply", &dir_arg]);
    let joined: PathBuf = d.join("p3_p2.png");
    let mut lines = stdout.lines();
    assert_eq!(lines.next(), Some(&*joined.to_string_lossy()));
    // The possible match is still only printed, not joined.
    assert!(
        lines.next().unwrap().starts_with("# imgcombine"),
        "{stdout}"
    );
    assert!(!d.join("p6_p5.png").exists());
    assert!(stderr.contains("1 spread, 1 possible"), "{stderr}");

    let img = image::open(&joined).unwrap();
    assert_eq!(img.dimensions(), (2 * W, H));
    // The left half of the join is p3, the left half of the original scene.
    assert_eq!(
        img.get_pixel(5, 5),
        image::open(d.join("p3.png")).unwrap().get_pixel(5, 5)
    );

    // The joined spread is twice as wide, so a second run leaves it alone.
    let (stdout2, stderr2) = run(&["--apply", &dir_arg]);
    assert_eq!(stdout2, stdout);
    assert!(stderr2.contains("1 already-joined skipped"), "{stderr2}");
}

#[test]
fn scores_lists_both_orders_of_every_neighbouring_pair() {
    let book = rtl_book();
    let (stdout, _) = run(&["--scores", &book.path().to_string_lossy()]);
    let mut lines = stdout.lines();
    assert_eq!(
        lines.next(),
        Some("left\tright\tgradcorr\tratio\tstructure\tverdict")
    );
    let rows: Vec<&str> = lines.collect();
    // 7 pages: 6 neighbouring pairs, each scored both ways round.
    assert_eq!(rows.len(), 12);
    let count = |v: &str| rows.iter().filter(|r| r.ends_with(v)).count();
    assert_eq!(count("\tspread"), 1);
    // The sky halves are identical, so they carry on both ways round.
    assert_eq!(count("\tpossible"), 2);
}

#[test]
fn skips_files_that_are_not_readable_images() {
    let book = rtl_book();
    let d = book.path();
    std::fs::write(d.join("notes.txt"), "not an image").unwrap();
    std::fs::write(d.join("broken.png"), "not really a png").unwrap();
    let (stdout, stderr) = run(&[&d.to_string_lossy()]);
    assert!(
        stderr.contains("skipping") && stderr.contains("broken.png"),
        "{stderr}"
    );
    assert!(!stderr.contains("notes.txt"), "{stderr}");
    assert!(stdout.starts_with("imgcombine "), "{stdout}");
}

#[test]
fn reports_a_missing_folder() {
    let out = TOOL.run(&["/no/such/folder"]);
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("failed to read /no/such/folder"));
}

#[test]
fn rejects_a_threshold_out_of_range() {
    let book = rtl_book();
    let out = TOOL.run(&["--threshold", "1.5", &book.path().to_string_lossy()]);
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("between 0 and 1"));
}
