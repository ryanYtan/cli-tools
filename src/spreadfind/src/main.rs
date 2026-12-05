mod seam;

use std::borrow::Cow;
use std::cmp::Ordering;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::thread;

use clap::{Parser, ValueEnum};
use imgcombine::{Align, Scale, TRANSPARENT, combine, default_output, load, output_format, save};

use seam::{Edges, Seam, Verdict};

/// Finds pairs of page images that are two halves of one picture (a
/// two-page spread) and prints an `imgcombine` command to join each pair.
///
/// A pair counts as a spread when shapes and lines crossing the seam line up
/// on both sides. Seams too plain to check that way (flat sky, a blank wall)
/// are listed as possible matches, commented out, when the colours carry on
/// smoothly. Pages wider than the rest are skipped as already joined.
#[derive(Parser)]
#[command(
    about = "Finds page images that are two halves of one picture, and prints imgcombine commands to join them",
    long_about = None
)]
struct Args {
    /// Folder of page images
    #[arg(default_value = ".")]
    dir: PathBuf,

    /// Compare every pair of pages, not just neighbours in name order
    #[arg(short, long)]
    all_pairs: bool,

    /// Which page of a spread goes on the left: ltr puts the earlier page (in name order) on the left, rtl the later one (as in Japanese books and manga), auto works it out from the spreads found
    #[arg(short, long, value_enum, default_value_t = Direction::Auto)]
    direction: Direction,

    /// How well the edges must line up (0-1) to count as a spread
    #[arg(short, long, default_value_t = 0.4)]
    threshold: f64,

    /// Join the spreads (not possible matches) instead of printing commands
    #[arg(long)]
    apply: bool,

    /// Print the scores for every pair compared, tab-separated, instead of commands
    #[arg(long, conflicts_with = "apply")]
    scores: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, ValueEnum)]
enum Direction {
    // Work it out from the spreads found.
    Auto,
    // Earlier page on the left.
    Ltr,
    // Later page on the left.
    Rtl,
}

const EXTENSIONS: [&str; 6] = ["png", "jpg", "jpeg", "webp", "bmp", "gif"];
/// Pages more than this many times the median width are taken to be spreads
/// that were already joined.
const JOINED_WIDTH: f64 = 1.5;
/// Pages whose widths differ by more than this factor aren't compared.
const MAX_WIDTH_RATIO: f64 = 1.25;
/// Heights may differ by this fraction (rounding when pages were exported).
const MAX_HEIGHT_DIFF: f64 = 0.01;
const JPEG_QUALITY: u8 = 90;

struct Page {
    path: PathBuf,
    width: u32,
    height: u32,
    edges: Edges,
}

/// Two pages that might be a spread, `a` before `b` in name order, with the
/// seam scored both ways round.
struct Candidate {
    a: usize,
    b: usize,
    /// `a` on the left.
    forward: Seam,
    /// `b` on the left.
    backward: Seam,
}

/// A pair to join, with `left` and `right` as indexes into the pages.
#[derive(Debug)]
struct Match {
    left: usize,
    right: usize,
    seam: Seam,
    verdict: Verdict,
}

fn main() -> ExitCode {
    common::run(env!("CARGO_PKG_NAME"), run)
}

fn run() -> common::Result {
    let args = Args::parse();
    if !(0.0..=1.0).contains(&args.threshold) {
        return Err("--threshold must be between 0 and 1".into());
    }

    let paths = list_images(&args.dir)?;
    let (pages, failures) = load_pages(paths);
    for e in &failures {
        eprintln!("spreadfind: skipping {e}");
    }
    let (pages, joined) = drop_joined(pages);

    let candidates = candidates(&pages, args.all_pairs);
    let (direction, votes) = match args.direction {
        Direction::Auto => vote(&candidates, args.threshold),
        d => (Some(d), None),
    };

    let mut out = io::stdout().lock();
    if args.scores {
        print_scores(&mut out, &pages, &candidates, args.threshold)?;
    } else {
        let matches = choose(&candidates, direction, args.threshold);
        for m in &matches {
            let (left, right) = (&pages[m.left], &pages[m.right]);
            if args.apply && m.verdict == Verdict::Spread {
                let joined = join(&left.path, &right.path)?;
                writeln!(out, "{}", joined.display())?;
            } else {
                writeln!(out, "{}", command(&left.path, &right.path, m))?;
            }
        }
        let count = |v| matches.iter().filter(|m| m.verdict == v).count();
        eprintln!(
            "spreadfind: {}, {} possible, among {}{}; {}",
            plural(count(Verdict::Spread), "spread"),
            count(Verdict::Possible),
            plural(pages.len(), "page"),
            if joined > 0 {
                format!(" ({joined} already-joined skipped)")
            } else {
                String::new()
            },
            describe_direction(direction, votes),
        );
    }
    Ok(())
}

/// Image files directly inside `dir`, in natural name order (page2 before page10).
fn list_images(dir: &Path) -> Result<Vec<PathBuf>, String> {
    let entries =
        fs::read_dir(dir).map_err(|e| format!("failed to read {}: {e}", dir.display()))?;
    let mut names: Vec<String> = entries
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|name| {
            Path::new(name).extension().is_some_and(|ext| {
                EXTENSIONS.contains(&ext.to_string_lossy().to_lowercase().as_str())
            })
        })
        .collect();
    names.sort_by(|a, b| natural_cmp(a, b));
    // Keep "page.png" rather than "./page.png" in printed commands.
    Ok(names
        .into_iter()
        .map(|n| {
            if dir == Path::new(".") {
                PathBuf::from(n)
            } else {
                dir.join(n)
            }
        })
        .collect())
}

/// Compares names so that runs of digits sort by value: "p2" < "p10".
fn natural_cmp(a: &str, b: &str) -> Ordering {
    let (mut a, mut b) = (a, b);
    loop {
        match (a.chars().next(), b.chars().next()) {
            (None, None) => return Ordering::Equal,
            (None, _) => return Ordering::Less,
            (_, None) => return Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let da = a.len() - a.trim_start_matches(|c: char| c.is_ascii_digit()).len();
                let db = b.len() - b.trim_start_matches(|c: char| c.is_ascii_digit()).len();
                let (na, nb) = (
                    a[..da].trim_start_matches('0'),
                    b[..db].trim_start_matches('0'),
                );
                let ord = na.len().cmp(&nb.len()).then_with(|| na.cmp(nb));
                if ord != Ordering::Equal {
                    return ord;
                }
                (a, b) = (&a[da..], &b[db..]);
            }
            (Some(x), Some(y)) => {
                if x != y {
                    return x.cmp(&y);
                }
                (a, b) = (&a[x.len_utf8()..], &b[y.len_utf8()..]);
            }
        }
    }
}

/// Decodes the pages across all cores, keeping their order. Returns the pages
/// that loaded and a message for each that didn't.
fn load_pages(paths: Vec<PathBuf>) -> (Vec<Page>, Vec<String>) {
    let threads = thread::available_parallelism().map_or(1, |n| n.get());
    let chunk = paths.len().div_ceil(threads).max(1);
    let results: Vec<Result<Page, String>> = thread::scope(|s| {
        let handles: Vec<_> = paths
            .chunks(chunk)
            .map(|chunk| s.spawn(move || chunk.iter().map(|p| load_page(p)).collect::<Vec<_>>()))
            .collect();
        handles
            .into_iter()
            .flat_map(|h| h.join().expect("page loader panicked"))
            .collect()
    });
    let mut pages = Vec::new();
    let mut failures = Vec::new();
    for r in results {
        match r {
            Ok(p) => pages.push(p),
            Err(e) => failures.push(e),
        }
    }
    (pages, failures)
}

fn load_page(path: &Path) -> Result<Page, String> {
    let img = load(path)?.to_luma8();
    let edges = Edges::new(&img).ok_or_else(|| format!("{}: too narrow", path.display()))?;
    Ok(Page {
        path: path.to_path_buf(),
        width: img.width(),
        height: img.height(),
        edges,
    })
}

/// Drops pages much wider than the median, which are most likely spreads
/// joined on an earlier run. Returns the rest and how many were dropped.
fn drop_joined(pages: Vec<Page>) -> (Vec<Page>, usize) {
    if pages.is_empty() {
        return (pages, 0);
    }
    let mut widths: Vec<u32> = pages.iter().map(|p| p.width).collect();
    widths.sort_unstable();
    let median = widths[widths.len() / 2] as f64;
    let before = pages.len();
    let kept: Vec<Page> = pages
        .into_iter()
        .filter(|p| p.width as f64 <= median * JOINED_WIDTH)
        .collect();
    let dropped = before - kept.len();
    (kept, dropped)
}

/// Whether two pages are close enough in size to be halves of one spread.
fn same_size(a: &Page, b: &Page) -> bool {
    let (ha, hb) = (a.height as f64, b.height as f64);
    let (wa, wb) = (a.width as f64, b.width as f64);
    (ha - hb).abs() <= ha.max(hb) * MAX_HEIGHT_DIFF && wa.max(wb) / wa.min(wb) <= MAX_WIDTH_RATIO
}

/// The pairs to score: neighbours in name order, or every pair.
fn candidates(pages: &[Page], all_pairs: bool) -> Vec<Candidate> {
    let pairs: Vec<(usize, usize)> = if all_pairs {
        (0..pages.len())
            .flat_map(|a| (a + 1..pages.len()).map(move |b| (a, b)))
            .collect()
    } else {
        (1..pages.len()).map(|b| (b - 1, b)).collect()
    };
    pairs
        .into_iter()
        .filter(|&(a, b)| same_size(&pages[a], &pages[b]))
        .map(|(a, b)| Candidate {
            a,
            b,
            forward: Seam::between(&pages[a].edges, &pages[b].edges),
            backward: Seam::between(&pages[b].edges, &pages[a].edges),
        })
        .collect()
}

/// Works out the reading direction from pairs that are a spread one way
/// round only. Returns it (None on a tie) and the votes (ltr, rtl).
fn vote(candidates: &[Candidate], threshold: f64) -> (Option<Direction>, Option<(usize, usize)>) {
    let (mut ltr, mut rtl) = (0, 0);
    for c in candidates {
        let fwd = c.forward.verdict(threshold) == Verdict::Spread;
        let back = c.backward.verdict(threshold) == Verdict::Spread;
        match (fwd, back) {
            (true, false) => ltr += 1,
            (false, true) => rtl += 1,
            _ => {}
        }
    }
    let direction = match ltr.cmp(&rtl) {
        Ordering::Greater => Some(Direction::Ltr),
        Ordering::Less => Some(Direction::Rtl),
        Ordering::Equal => None,
    };
    (direction, Some((ltr, rtl)))
}

/// Picks the pairs to join, each page in at most one: spreads before possible
/// matches, stronger before weaker. Returned in page order.
fn choose(candidates: &[Candidate], direction: Option<Direction>, threshold: f64) -> Vec<Match> {
    let oriented = |c: &Candidate, backward: bool| {
        let (left, right, seam) = if backward {
            (c.b, c.a, c.backward)
        } else {
            (c.a, c.b, c.forward)
        };
        Match {
            left,
            right,
            seam,
            verdict: seam.verdict(threshold),
        }
    };
    let mut options: Vec<Match> = candidates
        .iter()
        .map(|c| match direction {
            Some(Direction::Ltr) => oriented(c, false),
            Some(Direction::Rtl) => oriented(c, true),
            _ => {
                let (f, b) = (oriented(c, false), oriented(c, true));
                if better(&b, &f) == Ordering::Less {
                    b
                } else {
                    f
                }
            }
        })
        .filter(|m| m.verdict != Verdict::No)
        .collect();
    options.sort_by(better);

    let mut used = std::collections::HashSet::new();
    let mut chosen: Vec<Match> = Vec::new();
    for m in options {
        if !used.contains(&m.left) && !used.contains(&m.right) {
            used.insert(m.left);
            used.insert(m.right);
            chosen.push(m);
        }
    }
    chosen.sort_by_key(|m| m.left.min(m.right));
    chosen
}

/// Orders matches best first: spreads before possible matches; spreads by
/// how well edges line up, possible matches by how smoothly colours carry on.
fn better(x: &Match, y: &Match) -> Ordering {
    x.verdict.cmp(&y.verdict).then_with(|| match x.verdict {
        Verdict::Spread => y.seam.gradcorr.total_cmp(&x.seam.gradcorr),
        _ => x.seam.ratio.total_cmp(&y.seam.ratio),
    })
}

fn describe_direction(direction: Option<Direction>, votes: Option<(usize, usize)>) -> String {
    let name = match direction {
        Some(Direction::Ltr) => "reading left to right",
        Some(Direction::Rtl) => "reading right to left",
        _ => "reading direction unknown",
    };
    match votes {
        Some((ltr, rtl)) => format!("{name} (votes: {ltr} left to right, {rtl} right to left)"),
        None => format!("{name} (--direction)"),
    }
}

/// "1 spread", "2 spreads".
fn plural(n: usize, word: &str) -> String {
    if n == 1 {
        format!("{n} {word}")
    } else {
        format!("{n} {word}s")
    }
}

/// An `imgcombine` command for the match; possible matches are commented out
/// so piping the output to `sh` only joins spreads.
fn command(left: &Path, right: &Path, m: &Match) -> String {
    let cmd = format!(
        "imgcombine {} {}",
        shell_quote(&left.to_string_lossy()),
        shell_quote(&right.to_string_lossy())
    );
    let why = if m.seam.flat {
        "seam too plain to check"
    } else {
        "edges don't line up clearly"
    };
    match m.verdict {
        Verdict::Spread => format!("{cmd}  # spread: edges line up {:.2}", m.seam.gradcorr),
        _ => format!(
            "# {cmd}  # possible: {why}, but colours carry on (ratio {:.1})",
            m.seam.ratio
        ),
    }
}

/// Quotes `s` for a POSIX shell if it has anything but safe characters.
fn shell_quote(s: &str) -> Cow<'_, str> {
    let safe = |c: char| c.is_ascii_alphanumeric() || "._-+/,:@%=".contains(c);
    if !s.is_empty() && s.chars().all(safe) {
        Cow::Borrowed(s)
    } else {
        Cow::Owned(format!("'{}'", s.replace('\'', r"'\''")))
    }
}

/// Joins two pages as `imgcombine` would by default, returning the new file.
fn join(left: &Path, right: &Path) -> Result<PathBuf, String> {
    let output = default_output(left, right);
    let format = output_format(&output)?;
    let canvas = combine(
        &load(left)?,
        &load(right)?,
        Scale::None,
        Align::Center,
        0,
        TRANSPARENT,
    );
    save(canvas, &output, format, JPEG_QUALITY)?;
    Ok(output)
}

fn print_scores(
    out: &mut impl Write,
    pages: &[Page],
    candidates: &[Candidate],
    threshold: f64,
) -> io::Result<()> {
    writeln!(out, "left\tright\tgradcorr\tratio\tstructure\tverdict")?;
    for c in candidates {
        for (l, r, s) in [(c.a, c.b, c.forward), (c.b, c.a, c.backward)] {
            let verdict = match s.verdict(threshold) {
                Verdict::Spread => "spread",
                Verdict::Possible => "possible",
                Verdict::No => "no",
            };
            writeln!(
                out,
                "{}\t{}\t{:.3}\t{:.2}\t{:.2}\t{verdict}",
                pages[l].path.display(),
                pages[r].path.display(),
                s.gradcorr,
                s.ratio,
                s.structure,
            )?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use seam::tests::{image, scene};

    #[test]
    fn natural_order_sorts_numbers_by_value() {
        let mut names = vec!["p10.png", "p9.png", "p010b.png", "p1.png", "q.png", "p.png"];
        names.sort_by(|a, b| natural_cmp(a, b));
        assert_eq!(
            names,
            ["p.png", "p1.png", "p9.png", "p10.png", "p010b.png", "q.png"]
        );
        assert_eq!(natural_cmp("page0011", "page11"), Ordering::Equal);
    }

    #[test]
    fn quotes_only_when_needed() {
        assert_eq!(
            shell_quote("dir/page0011.xhtml.png"),
            "dir/page0011.xhtml.png"
        );
        assert_eq!(shell_quote("my page.png"), "'my page.png'");
        assert_eq!(shell_quote("it's.png"), r"'it'\''s.png'");
        assert_eq!(shell_quote(""), "''");
    }

    fn page(name: &str, w: u32, h: u32, f: impl Fn(u32, u32) -> u8) -> Page {
        Page {
            path: PathBuf::from(name),
            width: w,
            height: h,
            edges: Edges::new(&image(w, h, f)).unwrap(),
        }
    }

    /// A right-to-left book: p2 is the left half of a spread, p3 its right
    /// half; p1 and p4 are unrelated pages.
    fn rtl_book() -> Vec<Page> {
        let (w, h) = (150, 400);
        let spread = scene(1);
        vec![
            page("p1", w, h, scene(7)),
            page("p2", w, h, |x, y| spread(x + w, y)),
            page("p3", w, h, &spread),
            page("p4", w, h, scene(3)),
        ]
    }

    #[test]
    fn finds_spread_and_direction() {
        let pages = rtl_book();
        let cands = candidates(&pages, false);
        let (direction, votes) = vote(&cands, 0.4);
        assert_eq!(direction, Some(Direction::Rtl));
        assert_eq!(votes, Some((0, 1)));

        let matches = choose(&cands, direction, 0.4);
        assert_eq!(matches.len(), 1);
        assert_eq!((matches[0].left, matches[0].right), (2, 1));
        assert_eq!(matches[0].verdict, Verdict::Spread);
    }

    #[test]
    fn forced_wrong_direction_finds_nothing() {
        let pages = rtl_book();
        let cands = candidates(&pages, false);
        assert!(choose(&cands, Some(Direction::Ltr), 0.4).is_empty());
    }

    #[test]
    fn all_pairs_finds_spreads_that_are_not_neighbours() {
        let mut pages = rtl_book();
        // Move p3 to the end, away from its other half.
        let p3 = pages.remove(2);
        pages.push(p3);
        assert!(choose(&candidates(&pages, false), None, 0.4).is_empty());
        let matches = choose(&candidates(&pages, true), None, 0.4);
        assert_eq!(matches.len(), 1);
        assert_eq!((matches[0].left, matches[0].right), (3, 1));
    }

    #[test]
    fn each_page_joins_at_most_one_spread() {
        // p2 matches both neighbours (all three are slices of one picture);
        // only the better pair may be used.
        let (w, h) = (150, 400);
        let s = scene(2);
        let pages = vec![
            page("p1", w, h, &s),
            page("p2", w, h, |x, y| s(x + w, y)),
            page("p3", w, h, |x, y| s(x + 2 * w, y)),
        ];
        let matches = choose(&candidates(&pages, false), None, 0.4);
        assert_eq!(matches.len(), 1);
    }

    #[test]
    fn different_sizes_are_not_compared() {
        let s = scene(1);
        let pages = vec![
            page("p1", 150, 400, &s),
            page("p2", 150, 300, |x, y| s(x + 150, y)),
        ];
        assert!(candidates(&pages, false).is_empty());
    }

    #[test]
    fn already_joined_spreads_are_dropped() {
        let pages = vec![
            page("p1", 100, 50, |_, _| 0),
            page("p1_p2", 200, 50, |_, _| 0),
            page("p2", 100, 50, |_, _| 0),
        ];
        let (kept, dropped) = drop_joined(pages);
        assert_eq!(dropped, 1);
        assert_eq!(kept.len(), 2);
    }

    #[test]
    fn possible_matches_are_commented_out() {
        let seam = Seam {
            gradcorr: 0.0,
            ratio: 0.5,
            structure: 0.1,
            flat: true,
        };
        let m = Match {
            left: 0,
            right: 1,
            seam,
            verdict: Verdict::Possible,
        };
        let line = command(Path::new("a b.png"), Path::new("c.png"), &m);
        assert!(line.starts_with("# imgcombine 'a b.png' c.png"), "{line}");
    }
}
