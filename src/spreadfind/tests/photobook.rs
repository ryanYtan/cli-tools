//! Runs spreadfind on real pages from a right-to-left photobook, scaled down
//! to a quarter of their size. Labelled by hand: 12|11, 18|17 and 24|23 are
//! spreads; 9/10, 14/15 and 36/37 are pages from the same shoot that aren't.
//!
//! The pages are copyrighted, so they're kept out of git (see .gitignore) and
//! these tests skip when `tests/fixtures/` doesn't have them. `cli.rs` covers
//! the same ground on generated pages.

use std::path::{Path, PathBuf};
use std::process::Command;

use testutil::Tool;

const TOOL: Tool = Tool::new(env!("CARGO_BIN_EXE_spreadfind"));

const SPREADS: [(&str, &str); 3] = [
    ("page0012.jpg", "page0011.jpg"),
    ("page0018.jpg", "page0017.jpg"),
    ("page0024.jpg", "page0023.jpg"),
];
const NOT_SPREADS: [(&str, &str); 3] = [
    ("page0009.jpg", "page0010.jpg"),
    ("page0014.jpg", "page0015.jpg"),
    ("page0036.jpg", "page0037.jpg"),
];

/// The fixtures folder, or None (with a note) if any page is missing.
fn fixtures() -> Option<PathBuf> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let all_there = SPREADS
        .iter()
        .chain(&NOT_SPREADS)
        .flat_map(|(a, b)| [a, b])
        .all(|name| dir.join(name).is_file());
    if all_there {
        Some(dir)
    } else {
        eprintln!("skipping: photobook pages not found in {}", dir.display());
        None
    }
}

/// The `imgcombine` commands (not commented out) in spreadfind's output.
fn commands(stdout: &str) -> Vec<&str> {
    stdout
        .lines()
        .filter(|l| l.starts_with("imgcombine "))
        .collect()
}

fn joins(line: &str, dir: &Path, left: &str, right: &str) -> bool {
    line.starts_with(&format!(
        "imgcombine {} {}  #",
        dir.join(left).display(),
        dir.join(right).display()
    ))
}

#[test]
fn finds_the_labelled_spreads_in_neighbouring_pages() {
    let Some(dir) = fixtures() else { return };
    let out = TOOL.run(&[&dir.to_string_lossy()]);
    assert!(out.status.success(), "{out:?}");
    let stdout = String::from_utf8(out.stdout).unwrap();
    let cmds = commands(&stdout);
    assert_eq!(cmds.len(), 3, "{stdout}");
    for ((left, right), line) in SPREADS.iter().zip(&cmds) {
        assert!(joins(line, &dir, left, right), "{line}");
    }
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(stderr.contains("3 spreads"), "{stderr}");
    assert!(stderr.contains("reading right to left"), "{stderr}");
}

#[test]
fn same_shoot_pages_are_never_suggested() {
    let Some(dir) = fixtures() else { return };
    let dir = dir.to_string_lossy();
    for args in [vec![&*dir], vec!["--all-pairs", &*dir]] {
        let stdout = TOOL.stdout(&args);
        for (a, b) in NOT_SPREADS {
            for line in stdout.lines() {
                assert!(
                    !(line.contains(a) && line.contains(b)),
                    "{args:?} suggested {a} + {b}: {line}"
                );
            }
        }
    }
}

#[test]
fn all_pairs_finds_the_same_spreads() {
    let Some(dir) = fixtures() else { return };
    let stdout = TOOL.stdout(&["--all-pairs", &dir.to_string_lossy()]);
    let cmds = commands(&stdout);
    assert_eq!(cmds.len(), 3, "{stdout}");
    for ((left, right), line) in SPREADS.iter().zip(&cmds) {
        assert!(joins(line, &dir, left, right), "{line}");
    }
}

#[test]
fn forcing_the_wrong_direction_finds_no_spreads() {
    let Some(dir) = fixtures() else { return };
    let out = TOOL.run(&["--direction", "ltr", &dir.to_string_lossy()]);
    assert!(out.status.success());
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert!(commands(&stdout).is_empty(), "{stdout}");
    assert!(String::from_utf8_lossy(&out.stderr).contains("(--direction)"));
}

#[test]
fn prints_bare_names_for_the_current_folder() {
    let Some(dir) = fixtures() else { return };
    let out = Command::new(env!("CARGO_BIN_EXE_spreadfind"))
        .current_dir(dir)
        .output()
        .unwrap();
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert!(
        stdout.starts_with("imgcombine page0012.jpg page0011.jpg  # spread"),
        "{stdout}"
    );
}

#[test]
fn scores_lists_both_orders_of_every_neighbouring_pair() {
    let Some(dir) = fixtures() else { return };
    let stdout = TOOL.stdout(&["--scores", &dir.to_string_lossy()]);
    let rows: Vec<&str> = stdout.lines().skip(1).collect();
    // 12 pages: 11 neighbouring pairs, each scored both ways round.
    assert_eq!(rows.len(), 22);
    assert_eq!(rows.iter().filter(|r| r.ends_with("\tspread")).count(), 3);
}
