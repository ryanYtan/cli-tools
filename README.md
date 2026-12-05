# CLI Utilities
Useful CLI utilities, written in Rust.

## Install

Requires [Rust](https://rustup.rs). Then run:

```
./install.sh
```

This builds each tool in release mode and installs the binaries to
`/usr/local/bin` (already on `PATH` by default on macOS and Debian/Ubuntu),
using `sudo` if needed to write there. The script offers to install `rustup`
first if `cargo` isn't found.

## Development

Each tool is a crate under `src/`; any crate there with a `src/main.rs` is
picked up by `install.sh`. Shared error handling lives in `src/common` and CLI
test helpers in `src/testutil`. Run the tests with:

```
cargo test --workspace
```

## `guid`
Generates GUIDs (v4), lowercase unless `-u` is given.
```
Generates GUIDs (v4)

Usage: guid [OPTIONS]

Options:
  -c, --count <COUNT>                Number of GUIDs to generate [default: 1]
  -i, --from-integer <FROM_INTEGER>  Generate a GUID from a 128-bit integer
  -e, --empty                        Generate an empty GUID (all bits 0)
  -u, --uppercase                    Use uppercase letters
  -l, --lowercase                    Use lowercase letters (default)
  -h, --help                         Print help
```

## `urandom`
Generates a random string of `--size` characters drawn uniformly from
`--charset`, or random bytes printed as hex (`-x`) or written raw (`-b`).
```
Generate random data

Usage: urandom [OPTIONS]

Options:
  -i, --size <SIZE>        Number of characters to generate (bytes with --hex or --bytes) [default: 32]
  -c, --charset <CHARSET>  Character set to use [default: abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789]
  -x, --hex                Output as HEX
  -b, --bytes              Output as raw bytes
  -h, --help               Print help
```

## `mapit`
Maps each line from stdin to a value from a mapping file of `key:value`
lines. Keys, values and input lines are trimmed; lines with no mapping print
the `--default-value`.
```
Maps lines from stdin using a mapping file

Usage: mapit [OPTIONS] --input-mapping <INPUT_MAPPING>

Options:
  -i, --input-mapping <INPUT_MAPPING>  File containing the mapping
  -d, --map-delimiter <MAP_DELIMITER>  Delimiter used in the mapping file [default: :]
  -e, --default-value <DEFAULT_VALUE>  Default value to use if no mapping is found [default: ""]
  -h, --help                           Print help
```

## `textsplit`
Splits each line from stdin on a delimiter and prints each part on its own
line. Parts are trimmed unless `-T` is given.
```
Splits text into lines based on a delimiter

Usage: textsplit [OPTIONS]

Options:
  -d, --delimiter <DELIMITER>  Delimiter to split on [default: ,]
  -n, --ignore-empty           Do not write empty lines
  -T, --no-trim                Do not trim whitespace from lines
  -h, --help                   Print help
```

## `zargs`
A simpler `xargs`: runs the command once per line from stdin. Each line is
split on spaces, and `{0}`, `{1}`, etc. in the command are replaced with the
parts (`{{` and `}}` give literal braces), e.g.
`echo "a b c" | zargs -- echo "{1} {0} {2}"` prints `b a c`.
```
A simpler xargs. Use positional arguments in the command with {0}, {1} e.g. `echo "a b c" | zargs -- echo "{1} {0} {2}"`

Usage: zargs <COMMAND>...

Arguments:
  <COMMAND>...  Command to run

Options:
  -h, --help  Print help
```

## `epubc`
Crushes an EPUB's images down until the file hits a target size - useful
for making image-heavy EPUBs (scanned books, comics) less laggy on
e-readers. Text, fonts, and markup are left untouched; only JPEG quality
and, if that alone isn't enough, image resolution (for both JPEG and PNG)
are reduced. Image formats are never converted, so the OPF manifest's
declared media types stay valid. If an absolute target size isn't smaller
than the current file, nothing is done. The output is only written once it's
complete, so a failed run never leaves a broken file - even with `--in-place`.
```
Crushes an EPUB's images down until the file hits a target size

Usage: epubc [OPTIONS] --target-size <TARGET_SIZE> <INPUT>

Arguments:
  <INPUT>  EPUB file to crush

Options:
  -t, --target-size <TARGET_SIZE>  Target size, as a percentage of the current size (e.g. "30%") or an absolute size (e.g. "10MB", "500KB", "1.5GB"). If this is an absolute size that's not smaller than the current file, nothing is done
  -o, --output <OUTPUT>            Output file (default: <input-stem>.crushed.epub next to the input)
      --in-place                   Overwrite the input file instead of writing a new one
  -h, --help                       Print help (see more with '--help')
```
Example: `epubc book.epub --target-size 30%` or `epubc book.epub --target-size 10MB`.

## `pathsize`
Prints the size of a file, or the total size of a directory's contents
(recursively, without following symlinks). Defaults to bytes; unit flags
follow standard Unix conventions (`-k`/`-m`/`-g`/`-t` for a fixed unit, `-h`
to auto-scale like `du -h`/`ls -lh`), printed as e.g. `4.0K`, `2.9M`, `1.2G`.
```
Prints the size of a file, or the total size of a directory's contents

Usage: pathsize [OPTIONS] [PATH]

Arguments:
  [PATH]  Path to measure [default: .]

Options:
  -b, --bytes           Print size in bytes (default)
  -k, --kilo            Print size in kibibytes (1024 bytes)
  -m, --mega            Print size in mebibytes (1024^2 bytes)
  -g, --giga            Print size in gibibytes (1024^3 bytes)
  -t, --tera            Print size in tebibytes (1024^4 bytes)
  -h, --human-readable  Automatically scale to the largest unit that keeps the value readable
      --help            Print help
```

## `colsof`
Prints columns of an Excel sheet, one row per line. Columns are given as
1-based indexes or letters (`-c 1 3` or `-c A C`); only those with a value in
the first printed row are included, and empty cells in later rows print the
`--default-value`. The header row is skipped unless `-W` is given. Note that
`-c` defaults to `0`, which matches no column.
```
Prints the columns of an Excel sheet

Usage: colsof [OPTIONS] --sheet-name <SHEET_NAME> <FILE>

Arguments:
  <FILE>  Excel file to read

Options:
  -i, --sheet-name <SHEET_NAME>        Name or index of the sheet to read
  -w, --skip-header                    Skip the first row of the sheet (default)
  -W, --no-skip-header                 Print the first row of the sheet too
  -d, --delimiter <DELIMITER>          Delimiter to use between columns [default: " "]
  -t, --trim                           Trim whitespace from columns
  -c, --columns <COLUMNS>...           Column to read (either as index or letter) [default: 0]
  -f, --default-value <DEFAULT_VALUE>  Default value to use for empty cells [default: <EMPTY>]
  -h, --help                           Print help
```

## `dtail`
Tails logs from all running Docker containers matching any pattern - like
[`kubetail`](https://github.com/johanhaleby/kubetail), but for local Docker.
Each line is prefixed with a coloured, aligned label. Compose containers are
labelled (and matched) by service name, e.g. `kyberlifeorder` rather than
`myproject-kyberlifeorder-1`. It keeps watching for containers that start,
restart or are recreated later: new ones are tailed from their first line, and
restarted ones carry on where they stopped. Uses the `docker` CLI, so the
active Docker context is respected.
```
Tails logs from all running Docker containers matching any pattern, like kubetail

Usage: dtail [OPTIONS] [PATTERNS]...

Arguments:
  [PATTERNS]...  Regexes to match containers against (any match is tailed)

Options:
  -s, --since <SINCE>        Show logs since a time or duration (e.g. 10m, 1h, 2026-10-08T09:00); overrides --tail
  -n, --tail <TAIL>          Lines of history to show per container at startup [default: 10]
  -t, --timestamps           Show Docker timestamps
  -x, --exclude <EXCLUDE>    Skip containers matching this regex (repeatable)
  -g, --grep <GREP>          Only print lines matching this regex (case-insensitive)
  -1, --no-watch             Don't watch for new, restarted, or recreated containers; exit when all logs end
  -f, --full-names           Use full container names (for prefix and matching), not compose service names
      --interval <INTERVAL>  Seconds between checks for new containers [default: 2]
  -h, --help                 Print help
```
Example: `dtail order iam`, `dtail -x elastic -s 5m`, or `dtail -g 'error|exception'`.

## `imgcombine`
Combines two images side by side. When their heights differ, the shorter one
is aligned (`--align`, centred by default) and the space above/below it is
filled with `--fill`, or one image is resized (aspect ratio kept) so both
heights match: `--scale-down` shrinks the taller one, `--scale-up` grows the
shorter one. The output format comes from the extension (`.png`, `.jpg`,
`.webp`, `.gif`, `.bmp`). Empty space is transparent by default, except in
JPEGs, which can't store transparency and get white.
```
usage: imgcombine [OPTIONS] [LEFT] [RIGHT]

Combines two images side by side

Arguments:
  [LEFT]   Image to place on the left (or use -l)
  [RIGHT]  Image to place on the right (or use -r)

Options:
  -l, --left <LEFT>        Image to place on the left
  -r, --right <RIGHT>      Image to place on the right
  -o, --output <OUTPUT>    Output file; the format comes from its extension (default: <left>_<right>.<left's extension> next to the left image)
  -f, --fill <FILL>        Colour for empty space: #RGB, #RRGGBB, #RRGGBBAA, or a name like white, black, transparent [default: transparent, or white for formats without transparency like JPEG]
  -s, --scale-down         Scale the taller image down to the shorter image's height
  -u, --scale-up           Scale the shorter image up to the taller image's height
  -a, --align <ALIGN>      Where to place the shorter image vertically [default: center] [possible values: top, center, bottom]
  -g, --gap <GAP>          Pixels of fill between the two images [default: 0]
  -q, --quality <QUALITY>  JPEG quality, 1-100 [default: 90]
  -h, --help               Print help
```
Images can be given as arguments or with `-l`/`-r`, or mixed (arguments fill
whichever side has no flag). Example:
`imgcombine left.jpg right.jpg --fill '#FFFFFF'`, or
`imgcombine -l a.png -r b.png --scale-down -o both.png`. Quote colours that
start with `#` (bash treats an unquoted `#` as a comment), or leave the `#`
off: `--fill FFFFFF`.

## `spreadfind`
Finds page images that are two halves of one picture (a two-page spread in a
photobook, comic or magazine) and prints an `imgcombine` command to join each
pair. A pair counts as a spread when lines and shapes crossing the seam line up
on both sides, so pages from the same shoot with similar colours aren't
mistaken for one picture. Seams too plain to check that way (flat sky, a blank
wall), or whose edges line up only loosely, are listed as possible matches,
commented out, when the colours carry on smoothly across the seam. It aims to
catch most spreads rather than be perfect, so review the list before joining.

By default only neighbouring pages (in natural name order, so `page2` comes
before `page10`) are compared, and the reading direction is worked out from the
spreads found: in right-to-left books, such as Japanese photobooks and manga,
the later page goes on the left. Pages much wider than the rest are skipped as
already joined, so it's safe to run again.
```
usage: spreadfind [OPTIONS] [DIR]

Finds page images that are two halves of one picture, and prints imgcombine commands to join them

Arguments:
  [DIR]  Folder of page images [default: .]

Options:
  -a, --all-pairs              Compare every pair of pages, not just neighbours in name order
  -d, --direction <DIRECTION>  Which page of a spread goes on the left: ltr puts the earlier page (in name order) on the left, rtl the later one (as in Japanese books and manga), auto works it out from the spreads found [default: auto] [possible values: auto, ltr, rtl]
  -t, --threshold <THRESHOLD>  How well the edges must line up (0-1) to count as a spread [default: 0.4]
      --apply                  Join the spreads (not possible matches) instead of printing commands
      --scores                 Print the scores for every pair compared, tab-separated, instead of commands
  -h, --help                   Print help
```
Example output, with a summary on stderr:
```
$ spreadfind book/
imgcombine book/page0012.png book/page0011.png  # spread: edges line up 0.87
imgcombine book/page0018.png book/page0017.png  # spread: edges line up 0.94
# imgcombine book/page0030.png book/page0029.png  # possible: seam too plain to check, but colours carry on (ratio 0.8)
spreadfind: 2 spreads, 1 possible, among 40 pages; reading right to left (votes: 0 left to right, 2 right to left)
```
Pipe it to `sh` to join the spreads (possible matches stay commented out), or
use `--apply`. Use `--scores` to see why a pair was or wasn't matched.
