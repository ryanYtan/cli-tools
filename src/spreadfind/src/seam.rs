//! Measures how well one page's right edge carries on into another page's
//! left edge, as it does when the two pages are halves of one picture.

use image::GrayImage;

/// Rows every edge is resampled to, so pages of any size compare alike.
const PROFILE_LEN: usize = 512;
/// Smoothing radius, in profile rows, applied before taking gradients so
/// noise and JPEG artifacts don't count as structure.
const SMOOTH: usize = 2;
/// Columns averaged into each edge sample; the inner sample sits just inside.
const BAND: u32 = 2;
/// Below this much structure (spread of the brightness gradient down the
/// edge), an edge is too plain for gradient correlation to mean anything.
const FLAT: f64 = 0.5;
/// For plain edges: the largest seam jump, relative to the normal step
/// between columns, that still looks like one continuous picture.
const FLAT_MAX_RATIO: f64 = 2.0;
/// For edges with structure that don't line up well enough: a seam jump no
/// bigger than the normal step between columns still suggests one picture
/// (real spreads measured 0.6-0.9; the closest non-spread 2.4).
const SMOOTH_MAX_RATIO: f64 = 1.0;
/// Even if edges line up, a seam jump this much bigger than the normal step
/// between columns means the colours don't carry on: not one picture.
/// (Unrelated pages whose edges happened to line up measured 16-20.)
const SPREAD_MAX_RATIO: f64 = 5.0;
/// Lines crossing the seam at an angle meet the two edges at slightly
/// different heights, so edges may be shifted by up to this many profile
/// rows (of `PROFILE_LEN`) against each other to line up.
const MAX_SHIFT: usize = 2;

/// One side of a page, reduced to brightness profiles down its edge.
pub struct Edge {
    /// Brightness down the outermost columns.
    outer: Vec<f64>,
    /// Brightness down the columns just inside those.
    inner: Vec<f64>,
    /// Change in smoothed brightness from each row to the next.
    grad: Vec<f64>,
    /// Standard deviation of `grad`: how much goes on along the edge.
    structure: f64,
}

impl Edge {
    /// The edge whose outermost column is `x`, with `inward` (+1 or -1)
    /// pointing into the page.
    fn new(img: &GrayImage, x: u32, inward: i64) -> Self {
        let outer = resample(&column(img, x, inward));
        let inner_x = (x as i64 + inward * BAND as i64) as u32;
        let inner = resample(&column(img, inner_x, inward));
        let grad = gradient(&smooth(&outer, SMOOTH));
        let structure = std_dev(&grad);
        Self {
            outer,
            inner,
            grad,
            structure,
        }
    }
}

/// A page's left and right edges.
pub struct Edges {
    left: Edge,
    right: Edge,
}

impl Edges {
    /// None if the image is too narrow to have distinct edges.
    pub fn new(img: &GrayImage) -> Option<Self> {
        let w = img.width();
        if w < BAND * 4 || img.height() == 0 {
            return None;
        }
        Some(Self {
            left: Edge::new(img, 0, 1),
            right: Edge::new(img, w - 1, -1),
        })
    }
}

/// How well a left page's right edge meets a right page's left edge.
#[derive(Clone, Copy, Debug)]
pub struct Seam {
    /// Correlation (-1 to 1) of where brightness changes down each edge.
    /// Edges, lines and shapes crossing the seam push it towards 1.
    pub gradcorr: f64,
    /// Brightness jump across the seam, relative to the normal step between
    /// neighbouring columns inside each page. Around 1 or less means the seam
    /// looks like any other column boundary.
    pub ratio: f64,
    /// How much goes on along the plainer of the two edges (spread of its
    /// brightness gradient). Below `FLAT`, `gradcorr` can't be trusted.
    pub structure: f64,
    /// The plainer edge is below `FLAT`.
    pub flat: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Verdict {
    /// Edges line up: almost certainly one picture.
    Spread,
    /// Edges are too plain to check, or don't line up well enough, but the
    /// colours carry on smoothly across the seam.
    Possible,
    No,
}

impl Seam {
    pub fn between(left_page: &Edges, right_page: &Edges) -> Self {
        let (l, r) = (&left_page.right, &right_page.left);
        let jump = mean_abs_diff(&l.outer, &r.outer);
        let within = (mean_abs_diff(&l.outer, &l.inner) + mean_abs_diff(&r.outer, &r.inner)) / 2.0;
        Self {
            gradcorr: best_shifted_pearson(&l.grad, &r.grad, MAX_SHIFT),
            ratio: jump / (within + 1.0),
            structure: l.structure.min(r.structure),
            flat: l.structure.min(r.structure) < FLAT,
        }
    }

    /// `threshold` is the `gradcorr` needed to call it a spread.
    pub fn verdict(&self, threshold: f64) -> Verdict {
        let max_ratio = if self.flat {
            FLAT_MAX_RATIO
        } else if self.gradcorr >= threshold && self.ratio <= SPREAD_MAX_RATIO {
            return Verdict::Spread;
        } else {
            SMOOTH_MAX_RATIO
        };
        if self.ratio <= max_ratio {
            Verdict::Possible
        } else {
            Verdict::No
        }
    }
}

/// Brightness down column `x`, averaged with the next `BAND - 1` columns
/// going `inward`.
fn column(img: &GrayImage, x: u32, inward: i64) -> Vec<f64> {
    (0..img.height())
        .map(|y| {
            let sum: f64 = (0..BAND as i64)
                .map(|k| img.get_pixel((x as i64 + inward * k) as u32, y)[0] as f64)
                .sum();
            sum / BAND as f64
        })
        .collect()
}

/// Averages `v` into `PROFILE_LEN` equal bins (repeating values if `v` is
/// shorter).
fn resample(v: &[f64]) -> Vec<f64> {
    let n = v.len();
    (0..PROFILE_LEN)
        .map(|i| {
            let start = (i * n / PROFILE_LEN).min(n - 1);
            let end = ((i + 1) * n / PROFILE_LEN).clamp(start + 1, n);
            v[start..end].iter().sum::<f64>() / (end - start) as f64
        })
        .collect()
}

fn smooth(v: &[f64], radius: usize) -> Vec<f64> {
    (0..v.len())
        .map(|i| {
            let lo = i.saturating_sub(radius);
            let hi = (i + radius + 1).min(v.len());
            v[lo..hi].iter().sum::<f64>() / (hi - lo) as f64
        })
        .collect()
}

fn gradient(v: &[f64]) -> Vec<f64> {
    v.windows(2).map(|w| w[1] - w[0]).collect()
}

fn mean(v: &[f64]) -> f64 {
    v.iter().sum::<f64>() / v.len() as f64
}

fn std_dev(v: &[f64]) -> f64 {
    let m = mean(v);
    (v.iter().map(|x| (x - m).powi(2)).sum::<f64>() / v.len() as f64).sqrt()
}

/// Pearson correlation; 0 if either side is constant.
fn pearson(a: &[f64], b: &[f64]) -> f64 {
    let (ma, mb) = (mean(a), mean(b));
    let (mut ab, mut aa, mut bb) = (0.0, 0.0, 0.0);
    for (x, y) in a.iter().zip(b) {
        ab += (x - ma) * (y - mb);
        aa += (x - ma).powi(2);
        bb += (y - mb).powi(2);
    }
    if aa == 0.0 || bb == 0.0 {
        0.0
    } else {
        ab / (aa * bb).sqrt()
    }
}

/// The highest Pearson correlation of `a` and `b` with either shifted down by
/// up to `max_shift` places against the other.
fn best_shifted_pearson(a: &[f64], b: &[f64], max_shift: usize) -> f64 {
    let n = a.len().min(b.len());
    (0..=max_shift.min(n.saturating_sub(2)))
        .flat_map(|k| {
            [
                pearson(&a[k..n], &b[..n - k]),
                pearson(&a[..n - k], &b[k..n]),
            ]
        })
        .fold(f64::MIN, f64::max)
}

fn mean_abs_diff(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(x, y)| (x - y).abs()).sum::<f64>() / a.len() as f64
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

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

    /// A busy, smoothly varying, non-repeating scene defined for any x, so
    /// splitting it down the middle gives two halves whose edges meet
    /// seamlessly. Different seeds give unrelated scenes.
    pub fn scene(seed: u32) -> impl Fn(u32, u32) -> u8 {
        move |x, y| {
            let v = 0.65 * value_noise(x, y, 24, seed) + 0.35 * value_noise(x, y, 7, seed + 1000);
            (v * 255.0) as u8
        }
    }

    pub fn image(w: u32, h: u32, f: impl Fn(u32, u32) -> u8) -> GrayImage {
        GrayImage::from_fn(w, h, |x, y| image::Luma([f(x, y)]))
    }

    /// The left and right halves of a `2w`-wide picture.
    fn halves(w: u32, h: u32, f: impl Fn(u32, u32) -> u8) -> (Edges, Edges) {
        let left = image(w, h, &f);
        let right = image(w, h, |x, y| f(x + w, y));
        (Edges::new(&left).unwrap(), Edges::new(&right).unwrap())
    }

    #[test]
    fn halves_of_one_picture_are_a_spread() {
        let (l, r) = halves(200, 600, scene(0));
        let seam = Seam::between(&l, &r);
        assert!(seam.gradcorr > 0.6, "{seam:?}");
        assert!(seam.ratio < 1.5, "{seam:?}");
        assert_eq!(seam.verdict(0.4), Verdict::Spread);
    }

    #[test]
    fn halves_in_the_wrong_order_are_not() {
        let (l, r) = halves(200, 600, scene(0));
        assert_eq!(Seam::between(&r, &l).verdict(0.4), Verdict::No);
    }

    #[test]
    fn unrelated_pictures_are_not() {
        let a = Edges::new(&image(200, 600, scene(0))).unwrap();
        let b = Edges::new(&image(200, 600, scene(5))).unwrap();
        assert_eq!(Seam::between(&a, &b).verdict(0.4), Verdict::No);
    }

    #[test]
    fn plain_seam_that_carries_on_is_possible() {
        // A sky that brightens slowly downwards: no structure at the seam.
        let (l, r) = halves(200, 600, |_, y| (100 + y / 6) as u8);
        let seam = Seam::between(&l, &r);
        assert!(seam.flat, "{seam:?}");
        assert_eq!(seam.verdict(0.4), Verdict::Possible);
    }

    #[test]
    fn plain_edges_of_different_colours_are_not() {
        let a = Edges::new(&image(200, 600, |_, _| 40)).unwrap();
        let b = Edges::new(&image(200, 600, |_, _| 220)).unwrap();
        assert_eq!(Seam::between(&a, &b).verdict(0.4), Verdict::No);
    }

    #[test]
    fn plain_edge_against_a_busy_one_is_not() {
        let plain = Edges::new(&image(200, 600, |_, _| 128)).unwrap();
        let busy = Edges::new(&image(200, 600, scene(0))).unwrap();
        assert_eq!(Seam::between(&plain, &busy).verdict(0.4), Verdict::No);
    }

    #[test]
    fn resample_handles_short_and_long_columns() {
        assert_eq!(resample(&[1.0, 3.0]).len(), PROFILE_LEN);
        assert!(resample(&[1.0, 3.0]).iter().all(|&v| v == 1.0 || v == 3.0));
        let long: Vec<f64> = (0..PROFILE_LEN * 2).map(|i| (i / 2) as f64).collect();
        assert_eq!(resample(&long)[7], 7.0);
    }

    #[test]
    fn too_narrow_images_have_no_edges() {
        assert!(Edges::new(&image(7, 100, |_, _| 0)).is_none());
        assert!(Edges::new(&image(8, 100, |_, _| 0)).is_some());
    }

    fn seam(gradcorr: f64, ratio: f64, flat: bool) -> Seam {
        Seam {
            gradcorr,
            ratio,
            structure: if flat { 0.1 } else { 5.0 },
            flat,
        }
    }

    #[test]
    fn verdict_rules() {
        // Edges with structure: lined-up edges make a spread; failing that, a
        // seam as smooth as the inside of a page is still worth a look.
        assert_eq!(seam(0.8, 5.0, false).verdict(0.4), Verdict::Spread);
        assert_eq!(seam(0.8, 16.0, false).verdict(0.4), Verdict::No);
        assert_eq!(seam(0.1, 0.9, false).verdict(0.4), Verdict::Possible);
        assert_eq!(seam(0.1, 2.4, false).verdict(0.4), Verdict::No);
        // Plain edges: gradcorr is noise, so only the ratio counts, and never
        // for more than a possible match.
        assert_eq!(seam(0.9, 1.5, true).verdict(0.4), Verdict::Possible);
        assert_eq!(seam(0.9, 3.0, true).verdict(0.4), Verdict::No);
    }

    #[test]
    fn shifted_pearson_finds_offset_match() {
        let a: Vec<f64> = (0..50).map(|i| ((i * 7) % 11) as f64).collect();
        let b: Vec<f64> = a[2..].iter().chain(&[0.0, 0.0]).copied().collect();
        assert!(pearson(&a, &b) < 0.5);
        assert!((best_shifted_pearson(&a, &b, 2) - 1.0).abs() < 1e-9);
        assert!((best_shifted_pearson(&b, &a, 2) - 1.0).abs() < 1e-9);
        assert!(best_shifted_pearson(&a, &b, 1) < 0.9);
    }

    #[test]
    fn pearson_of_constant_is_zero() {
        assert_eq!(pearson(&[1.0, 1.0, 1.0], &[1.0, 2.0, 3.0]), 0.0);
        assert!((pearson(&[1.0, 2.0, 3.0], &[2.0, 4.0, 6.0]) - 1.0).abs() < 1e-9);
    }
}
