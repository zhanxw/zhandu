# zhandu terminal guide

A fast disk usage explorer written in Rust for **Windows, Linux, and macOS**. Scan recursively, browse with arrow keys, and compare usage by owning group or user. The optional [zhandu-vis browser companion](#optional-browser-companion-zhandu-vis) adds eight interactive views of saved scans without changing the scanner.

[Download the latest release](https://github.com/zhanxw/zhandu/releases/latest) · [Build status](https://github.com/zhanxw/zhandu/actions/workflows/ci.yml)

[![Headless scan and automatic refresh](https://raw.githubusercontent.com/zhanxw/zhandu/main/docs/demo/zhandu-refresh.gif)](https://github.com/zhanxw/zhandu/raw/refs/heads/main/docs/demo/zhandu-refresh.mp4)

[Watch automatic refresh (14 seconds)](https://github.com/zhanxw/zhandu/raw/refs/heads/main/docs/demo/zhandu-refresh.mp4): headless scan, updated results, full paths, and pause/resume. Synthetic sample files; playback is condensed for the introduction.

## Demo

[![14-second introduction: terminal scanning and all eight zhandu-vis lenses](https://raw.githubusercontent.com/zhanxw/zhandu/main/docs/demo/zhandu-intro.gif)](https://github.com/zhanxw/zhandu/blob/main/docs/demo/zhandu-intro.mp4)

[Watch or download the 14-second introduction](https://github.com/zhanxw/zhandu/raw/refs/heads/main/docs/demo/zhandu-intro.mp4): terminal browsing → eight browser lenses → user filtering → directory navigation. Recorded with synthetic sample data; browser file sizes are illustrative.

[Terminal-only walkthrough (13 seconds)](https://github.com/zhanxw/zhandu/raw/refs/heads/main/docs/demo/zhandu-demo.mp4) · [Viewer guide](../zhandu-vis/README.md) · [Million-file validation](../zhandu-vis/BENCHMARK.md)

## Run

Install or upgrade the latest prebuilt binary without Cargo/Rust:

**macOS / Linux** (Intel/x64 or ARM64):

```sh
curl -fsSL https://raw.githubusercontent.com/zhanxw/zhandu/main/install.sh | sh
```

**Windows x64** (PowerShell):

```powershell
irm https://raw.githubusercontent.com/zhanxw/zhandu/main/install.ps1 | iex
```

Run the same command again to upgrade. Downloads are verified against the release's SHA-256 manifest before replacing the executable. No administrator access is required. Close zhandu before upgrading on Windows.

On macOS/Linux the default destination is `~/.local/bin`. If it is not already on your PATH, add `export PATH="$HOME/.local/bin:$PATH"` to your shell configuration (`~/.zshrc` or `~/.bashrc`) and run it in your current terminal. Windows installs to `%LOCALAPPDATA%\zhandu\bin` and adds it to your user and current PowerShell PATH.

Set `ZHANDU_INSTALL_DIR` to choose another destination, or `ZHANDU_VERSION` to pin a release such as `v0.7.0`:

```sh
curl -fsSL https://raw.githubusercontent.com/zhanxw/zhandu/main/install.sh | ZHANDU_VERSION=v0.7.0 sh
```

Linux binaries require glibc 2.35+ on x64 or 2.39+ on ARM64; Alpine/musl needs a source build. Other Windows architectures are not included in the binary installer.

Alternatively, [download an archive](https://github.com/zhanxw/zhandu/releases/latest) manually, or install/upgrade on any supported OS with Rust installed:

```sh
cargo install zhandu --locked
```

`-g GROUP` (or `--group GROUP`) counts only entries owned by that group, including matching files inside directories owned by other groups. It accepts group names or Unix GIDs; on Windows, use a primary-group account name or SID. The filter applies to both TUI and JSON totals.

For a local source build, the executable is `target/release/zhandu` (`target/release/zhandu.exe` on Windows).

```sh
# From the project directory: scan the current directory
./target/release/zhandu

# Browse a particular directory, starting with group totals
./target/release/zhandu /shared/project --view groups

# Filter by group or user (names or numeric IDs)
./target/release/zhandu /shared/project -g research
./target/release/zhandu /shared/project --group 1001 --user 1002

# Reduce parallelism on shared storage; stay within one filesystem
./target/release/zhandu /shared/project --threads 2 -x

# Exact basename exclusions, applied at every depth
./target/release/zhandu . --exclude target --exclude .git

# Noninteractive, machine-readable totals
./target/release/zhandu /shared/project --json

# Include readable sizes alongside exact byte counts
./target/release/zhandu /shared/project --json --human-readable
```

Use the binary's absolute path from another directory to scan that directory, or install it on your PATH with `cargo install --path . --locked` from this project. No global installation was performed during development.

## Live scan results

The TUI opens as soon as the scan root is ready. Files, directory sizes, user/group totals, and errors update as metadata batches arrive, with screen refreshes up to five times per second. Directory completeness updates as each branch finishes. Browse and change filters while scanning; the current path and selected entry are preserved when sorting or finalizing results.

`Scanning - PARTIAL` means unvisited contents are not counted yet. Provisional directory and owner totals use `~`; an uncertain zero is shown as `…`, not as an empty directory. Percentages are withheld until a scan finishes without errors. After scan errors, aggregate totals remain labeled as incomplete; press `e` for affected paths. Each directory has a Status column: scanning, scanned (awaiting final accounting), complete, or an error count. Live aggregate sizes remain provisional until deterministic hard-link reconciliation finishes. Errors propagate to ancestors without making unaffected siblings incomplete. Cached rows stay labeled cached until final reconciliation, because stale/missing children may still contribute. Hard links count once, but which directory receives their usage can change when the final deterministic scan replaces the preview. Marking/deletion becomes available only after scanning finishes. `q` or Ctrl-C cancels an active scan; Esc clears filters while browsing.

Live results use a bounded update queue and an additional partial tree; memory still grows with the number of entries. JSON remains a single final report. This streams the current scan; it does not watch for later filesystem changes.

## Persistent scan cache

Caching is enabled by default for the TUI. While scanning, zhandu saves a partial checkpoint every **60 seconds** when new results have arrived. After a finished scan, it saves the final SQLite snapshot. Error-free and partial snapshots are stored separately; the newest finished snapshot opens next time, with partial snapshots explicitly labeled. The next launch displays that snapshot with **CACHED - refreshing** and its age, then updates existing rows and adds newly discovered files while rescanning. Missing files and directories disappear when the complete fresh tree replaces the preview. Unvisited entries remain stale until then, so intermediate totals may mix cached and fresh data. Marking/deletion stays disabled throughout refresh.

On macOS, eligible scans on the local system APFS Data volume use FSEvents to refresh changed subtrees and reuse unchanged cached file metadata. Every directory is revalidated for identity, permissions and access; directory timestamps alone never authorize reuse. The checkpoint is saved transactionally with the snapshot, and an unchanged refresh advances it without rewriting all node records. The status line reports journal reuse or the reason for a full-scan fallback.

A full scan is used when history is missing, dropped, ambiguous or times out; after a reboot, volume/credential/mount change; for incomplete snapshots or hard links; and on Linux, Windows, external drives and unsupported filesystems. Recent hard-link events can conservatively cause repeated full scans even after the extra link is removed. Use `--no-journal` to retain cached previews but always scan every entry. Old caches require one full scan to establish a checkpoint. JSON always scans fresh and does not read/write the cache. Refresh happens at startup or with `r`; this is not a continuous filesystem watcher. Like full scans, journal refresh is not an atomic filesystem snapshot. [Design and benchmarks](../docs/performance/2026-12-03-journal/README.md).

```sh
zhandu /shared/project                       # load previous results and refresh
zhandu /shared/project --no-cache            # neither read nor write a cache
zhandu /shared/project --no-journal          # cached preview, full metadata refresh
zhandu /shared/project --cache-db /path/to/private/scans.sqlite3
```

### Default database location

The database is stored in the current user's cache directory, independently of the directory being scanned:

| Operating system | Default database path |
| --- | --- |
| Linux | `$XDG_CACHE_HOME/zhandu/scans.sqlite3` when `XDG_CACHE_HOME` is an absolute path; otherwise `~/.cache/zhandu/scans.sqlite3` |
| macOS | `~/Library/Caches/zhandu/scans.sqlite3` |
| Windows | `%LOCALAPPDATA%\zhandu\scans.sqlite3` |

The database is created at the first periodic checkpoint, save-on-cancel, or finished scan (including a scan with permission errors). Use `--cache-db PATH` to choose a different database location, or `--no-cache` to disable cache reads and writes.

Snapshots are keyed by canonical root path, root filesystem identity, `--exclude` settings and `--one-file-system`. User/group filters, sort order and worker count reuse the same snapshot. Raw filenames are preserved losslessly; Windows owners are stored as persistent SIDs. The 16 most recently saved root/configurations are retained, each with up to one complete and one partial snapshot. SQLite reuses freed pages; deleting the database while zhandu is closed resets the cache and reclaims its file space.

Snapshot replacement is transactional. Pressing `q` or Ctrl-C during a scan saves the currently displayed partial results before exiting with status 130; the terminal shows “Saving partial results…” and reports the save outcome after closing. Periodic saves run on one background worker at a time. Cancellation waits for any pending save, then saves the latest preview. `--no-cache` disables both behaviors; JSON continues to scan without caching.

Partial checkpoints never replace the last complete snapshot, never contain a journal checkpoint, and remain explicitly incomplete even if they report no filesystem errors. On restart, they provide an immediate preview followed by a full refresh; they do not resume at the last visited file. During a cached refresh, a checkpoint can contain a mixture of old and newly discovered rows, all treated as unverified. A completed refresh takes precedence over any delayed periodic save. An abrupt kill or power loss retains the last committed checkpoint, not necessarily the latest in-memory progress.

Checkpoints currently rewrite the reachable preview in one transaction. A tree copy is taken when a save starts; large scans therefore need additional memory and may briefly pause the UI while copying. Database writing and reconstruction run in the background. If a save takes longer than 60 seconds, another is not queued until it finishes; browsing and scanning continue. Write errors leave the previous snapshot intact and appear in the status line.

A finished scan with errors updates only the partial snapshot, preserving the last complete snapshot. A newer complete scan replaces both. Older concurrent scans cannot overwrite newer saved results. Partial snapshots retain error details and per-directory completeness. Version-1, version-2 and version-3 databases migrate transactionally to version 4 without discarding saved results. Older zhandu versions cannot read version-4 caches; use a different `--cache-db` when downgrading. A successful rescan after deletion updates the cache too. Missing, corrupt, inaccessible, incompatible or busy caches fall back to live scanning with a status message; cache errors do not prevent browsing. On Unix, newly created cache directories use mode 0700 and databases use 0600; existing databases must be private and owned by the current user. Cached metadata includes file paths and ownership, but no file contents.

## Mark and delete files

Press `d` to show files as well as directories in the browser; the layout and owner filter stay unchanged. Use Tab to focus the browser if needed. Use **Space** to toggle a file's `[x]` mark and advance the cursor. Marks persist across directories and filter changes; the status line shows their count and estimated reclaimable allocated bytes. `c` clears all marks.

Press **x** to review every marked path, including marks outside the current directory/filter. Scroll with arrows. **Esc** returns without deleting. Type **DELETE** and press Enter to permanently delete the reviewed files. Quitting without confirmation discards marks. Directories, symlinks and special files cannot be marked; enter directories to select individual files. This prevents a recursive delete from including hidden or differently owned contents.

Deletion and rescanning run in the background. The result lists deleted and failed/skipped files and estimated space reclaimed; failed entries must be explicitly marked again. The file listing and ownership totals refresh after deletion. Ctrl-C stops before the next file and waits for the worker before exiting; completed deletions cannot be undone.

Files changed or replaced since marking, or whose parent directories no longer match the scan, are skipped. Unix deletion uses directory handles and does not follow symlink parents; Windows uses verified file handles. Unix cannot atomically compare a final filename's inode and unlink it, so avoid deletion in directories being concurrently renamed or modified by untrusted processes. Files must be readable for verification on Unix. No recursive deletion or trash recovery is provided.

Space reclaimed is an **estimate**, based on current allocated bytes of successfully deleted files whose last hard link was removed. Open handles, filesystem snapshots, shared/reflink blocks, compression, and concurrent changes can make actual free-space gains differ. Remaining hard links contribute zero to the estimate. Estimates always use allocated bytes, even in apparent-size mode.

## Build

Requires Rust 1.89 or newer. SQLite is bundled; no separate SQLite installation is required. Native Windows (MSVC), Linux, and macOS builds are supported. Cargo.lock pins the dependency versions used for this build.

```sh
cargo build --release --locked
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
```

Use the release build for performance measurements. The first dependency download requires internet access; subsequent builds can use `--offline`.

## Keyboard controls

| Key | Action |
| --- | --- |
| Space | Mark/unmark the highlighted regular file and advance |
| x | Review all marked files; type `DELETE` then Enter to permanently delete |
| c | Clear all marks |
| Up / Down, or k / j | Move selection |
| Right / Enter | From owner panel: focus directory panel; from directory panel: open selected directory |
| Left / Backspace, or h | In the browser, go to the parent directory; stop at the scan root without changing focus |
| Tab / Shift-Tab | Switch owner/browser focus in two-panel mode; no layout change in single-panel mode |
| g / u | Show two panels and focus Groups / Users, keeping the browser path and cursor |
| v | Toggle single/two-panel layout, retaining path, filters, browser selection and scroll |
| d | Toggle directories-only / files-and-directories, retaining layout and focus |
| / | Search names or owners in the focused panel (case-insensitive substring); Enter finishes typing |
| Escape | Close help/error panel first; otherwise clear focused-panel search before clearing both ownership filters |
| r | Refresh in the background, preserving navigation and filters; revalidate existing marks |
| z | Hide/show known zero-usage entries; retain uncertain directories |
| a | Toggle allocated disk usage / apparent size |
| s | Toggle size / name sorting |
| Home / End, PageUp / PageDown | Navigate long lists |
| e | Inspect scan errors; up/down scroll |
| i | Inspect selected path, ownership, sizes, status, and marking eligibility; Esc returns |
| ? | Help |
| p | Show/hide percentage columns in both panels (shown by default) |
| Shift+C | Toggle size colors (on by default): yellow ≥1 GiB, red ≥100 GiB; uses allocated/apparent size mode |
| q | Close help/error/details when open; otherwise quit the browser |
| Ctrl-C | Cancel / interrupt |

The default layout has two panels: a Users/Groups selector on the left and a directory browser on the right (stacked on narrow terminals). The browser initially shows directories only. Press **g** or **u** to focus the corresponding owner selector. **All groups** and **All users** stay pinned; **Home**, then **Enter** selects All while preserving the other filter. The selected owner controls the browser at the current path. **Enter/Right** from owners focuses the browser; **Tab** switches focus between panels.

In the browser, **Enter/Right** opens a directory and **Left/Backspace** always goes to its parent, stopping at the scan root. These keys never transfer focus back to owners. Press **d** to reveal files or return to directories-only; it does not change layout, path, filters or focus. Files can be marked with Space directly in the two-panel browser. Press **v** to expand the browser to a single panel, and **v** again to restore two panels with focus in the browser. Selection and scroll position are retained where the terminal size permits. `u`/`g` also restore two panels and focus the owner selector. Use `--view directories` for an explicit single-panel startup with files visible; `--view users` (default) and `--view groups` start with two panels.

Owner totals always describe the current browser directory. A selected owner with no matching entries remains selected with an explicit zero-result message. User and group filters combine with AND. Esc clears the focused panel's search first, then both filters, without switching layout. Names resolve asynchronously; numeric IDs or Windows SIDs remain visible when lookups fail. `--numeric-ids` disables display-name lookup. Named user/group filters remain visible beneath the path. The footer advertises `v: single panel` / `v: two panels` and the next `d` action.

The initial screen reports scan progress and supports cancellation. Browsing opens as metadata arrives, or after a saved cache loads. Subsequent navigation and ownership filtering use the in-memory tree and do not rescan the disk.

Search with **/** in the focused panel, type a name or owner ID, then press **Enter** to navigate the matches. Search filters the visible list, not disk-usage totals or existing file marks. The All row remains visible during owner search. User/group pickers search independently from directory names. Entering another directory clears the browser search; layout and file-visibility toggles preserve it. Shortcut letters (including `q`, `x`, and Space) are text while typing a search. **Esc** clears it without changing the committed ownership filters.

Both panels use the current path. Switching layout or reopening the owner selector does not establish a new navigation boundary.

## Accounting rules

- **On Unix, group means each file's owning GID and user means its UID.** On Windows, these are the file security descriptor’s primary-group SID and owner SID, not the groups in its access-control list. Supplementary group memberships do not duplicate usage. A directory's ownership does not determine the ownership of its descendants.
- Allocated usage is Unix metadata block count × 512 bytes, or Windows `FILE_STANDARD_INFO.AllocationSize`. Apparent usage is logical length, including directory and symlink lengths. Sparse files can have much larger apparent sizes.
- Hidden files and directories are included. Git ignores are not applied. Symlinks within the tree are counted but never followed; an explicit root symlink resolves to its target. Windows reparse points, including junctions, are also not traversed.
- Hard-linked non-directory inodes are counted once by `(device, inode)` on Unix or `(volume serial, file index)` on Windows, attributed to the first path in sorted depth-first traversal. Additional paths show a hard-link marker and zero attributed bytes. A subtree can therefore have a different total when scanned independently. Shared blocks from APFS clones/reflinks and snapshots are not deduplicated.
- Directory metadata blocks belong to that directory's UID/GID. `[directory itself]` makes the directory view reconcile: its own usage plus child totals equals the current subtree total.
- “Inodes” counts attributed objects, including directories and symlinks. Duplicate hard-link paths contribute zero. Zero-attribution files are omitted when an owner filter is active; directories remain visible.
- `-x` excludes entries on other devices, including those mountpoint entries. `--exclude NAME` skips exact basenames and their descendants; it is not a glob or a relative-path pattern.
- Filesystem scans are not atomic snapshots. Unreadable/disappearing paths produce **INCOMPLETE** results, an error count, and up to 100 error details. Explicit exclusions are intentional scope limits, not errors.
- Allocated totals are file-attributed estimates, not a promise of reclaimable physical space or a replacement for filesystem quotas / `df`.

## JSON and exit codes

`--json` emits schema version 1 with both allocated and apparent bytes, unique inode counts, per-group/per-user totals, immediate child summaries, directory self-usage, active filters, elapsed time, and completeness/errors. `--apparent-size` changes sorting; both byte measures remain in JSON. Unix ownership records use numeric IDs. Windows records additionally contain a persistent `sid` string; their numeric `id` values are process-local intern keys and must not be compared across runs. Windows command-line filters accept account names (for example `DOMAIN\user`) or SID strings (`S-1-...`), rather than Unix-style numeric IDs. Names and paths are escaped display strings; do not treat them as unescaped filesystem paths. The export is a summary, not a persistent scan cache.

Add `--human-readable` to `--json` to include `allocated_human` and `apparent_human` in every usage object: totals, directory self-usage, users, groups, and children. These strings use powers of 1024 (KiB, MiB, GiB, etc.) with one decimal place, matching the TUI. Exact numeric byte counts and inode counts remain available; the default JSON is unchanged. For example:

```json
{
  "allocated": 1048576,
  "apparent": 1073741824,
  "inodes": 1,
  "allocated_human": "1.0 MiB",
  "apparent_human": "1.0 GiB"
}
```

`--human-readable` requires `--json`. It changes presentation only, including when combined with owner filters or `--apparent-size`.


| Code | Meaning |
| --- | --- |
| 0 | Scan completed without reported filesystem errors |
| 1 | Fatal error |
| 2 | Partial scan/deletion, or command-line usage error (Clap) |
| 130 | Cancelled or interrupted |

When piping output, use `--json`; interactive mode requires terminal input and output.

## Performance

[Linux and Windows GitHub Actions benchmarks](../docs/performance/2026-12-03-actions/README.md) compare scan speed and peak memory before and after the optimizations. Linux shows measurable speed gains; Windows primarily shows lower memory use, with scan speed largely unchanged on these fixtures.

Directory traversal and file metadata retrieval share a fixed-size Rayon work-stealing pool. macOS reads regular-file metadata in bulk, including UID/GID; Unix fallback reads resolve names relative to the parent directory. Live ownership updates propagate once per batch, and file nodes avoid inline empty owner maps. Sorted depth-first construction preserves deterministic hard-link attribution.

Automatic concurrency is capped at eight workers, using macOS performance cores when available. Detected Linux rotational disks and macOS non-local mounts use at most two workers. Use `--threads` (1–256) to override these conservative defaults.

Paired seven-run warm-cache benchmarks on macOS ARM64, against zhandu revision `1c4c5b5`, with 30,000 files and eight workers:

| Layout | Before | After | Speedup | Peak RSS, before → after |
| --- | ---: | ---: | ---: | ---: |
| One folder × 30,000 files | 63.4 ms | 55.2 ms | 1.15× | 22.0 → 20.2 MiB |
| 300 sibling folders × 100 files | 42.7 ms | 25.3 ms | 1.69× | 21.2 → 19.5 MiB |
| 100 nested folders × 300 files | 109.5 ms | 53.2 ms | 2.06× | 22.0 → 18.4 MiB |

Live-consumer benchmarks also improved by about 2× on sibling and nested fixtures, including cached-preview refresh. Those measurements exclude terminal painting and SQLite I/O. Ownership reports matched the baseline and allocated totals matched system `du`; these are workload-specific results, not cross-platform performance guarantees. Cache refresh still validates every file; journal-based skipping is deferred. See [PERFORMANCE.md](../PERFORMANCE.md) for methodology, raw samples, implementation details, limitations and historical measurements.

Reproduce with Python 3:

```sh
python3 scripts/benchmark.py target/release/zhandu
```

The script creates and removes its own temporary fixture, verifies totals against `du`, and saves timings and memory measurements to `benchmark-results/local.json`. It does not flush system caches. Memory grows with file count and directory/owner combinations; the persistent cache accelerates access to previous results, but the live tree still resides in memory.

## Verification and platform status

Local validation and native CI coverage:

- Rust tests: sparse files, hard links across directories, symlinks/loops, hidden files, exclusions, denied directories, cancellation, deep trees, serial/parallel agreement, CLI output, ownership accounting, navigation, tiny terminal sizes, changed-file rejection, ancestor swaps, deletion failures, and hard-link reclaim estimates.
- A real second-group fixture using an existing permitted supplementary group; synthetic metadata also covers different UIDs and combined UID/GID filters.
- Real PTY checks for keyboard navigation, resizing, normal quit, fatal scan errors, SIGINT, scan cancellation, mark/review/cancel/delete/rescan, and terminal-mode restoration.
- Formatting and Clippy with warnings denied; optimized release build.

```sh
python3 scripts/pty_smoke.py target/release/zhandu
```

The GitHub Actions workflow builds and tests five native targets: Windows x64, Linux x64/ARM64, and macOS Intel/Apple Silicon. See the linked Actions run for current platform results. Windows has dedicated native metadata, hard-link, SID filter, and filename-escaping tests; terminal rendering/navigation is exercised with Ratatui’s test backend. Real PTY tests run on Linux/macOS. Real multi-group and permission-denial tests explicitly report a skip when their host permissions cannot exercise the case. Linux-specific non-UTF-8 filename coverage is also configured; APFS rejects such filenames, so escaping is additionally unit-tested without filesystem creation. Cross-device mount exclusion has not been exercised against a mounted integration fixture.

## Automated releases

The [build workflow](../.github/workflows/ci.yml) runs on main-branch pushes, pull requests, and manual dispatch. Push a version tag matching Cargo.toml (for example `v0.1.0`) to run all five native test/build jobs and publish archives automatically. Publishing waits for every build to succeed, validates the complete archive set, uploads SHA-256 checksums, and only then makes the release public. A published version is never overwritten by a rerun.

Linux x64 builds target glibc 2.35+; Linux ARM64 targets glibc 2.39+. Windows uses MSVC on Windows Server 2022; NTFS is the primary validated filesystem. Metadata/security access failures are reported as incomplete scans. ReFS/FAT/network-share behavior is not validated. Archives are not notarized or Authenticode-signed.

## Layout

- `src/scan.rs`: parallel metadata traversal, deduplication, progress/errors.
- `src/platform.rs` and `src/platform/windows.rs`: Unix metadata and Windows native file/security APIs.
- `src/model.rs`: tree, ownership aggregation, filtering, terminal-safe display.
- `src/ui.rs`: TUI, navigation, asynchronous account-name resolution.
- `src/main.rs`: command line, JSON reports, exit handling.
- `tests/accounting.rs`: filesystem and command-line integration tests.
- `scripts/`: real-terminal smoke tests and reproducible benchmark.

MIT licensed. Dependencies retain their own licenses.

### Refresh and visibility

Press `r` to refresh without restarting. Browse the previous results while metadata updates. Marking and deletion stay disabled until the refresh finishes. Changed or missing marked files are unmarked; deletion still independently checks each file at confirmation. A failed refresh keeps the existing results visible as stale and allows `r` to retry, with deletion disabled. `z` hides known zero-usage entries without hiding uncertain directories or changing totals or marks. The footer always shows marked-file count and estimated reclaimable space, including when there are scan errors. Cache age remains visible during refresh and search.

The list headers show matching/eligible counts. Empty searches explain how to clear the query without changing totals or marks. If the selected owner disappears after refresh, its zero-result selection remains explicit rather than changing to another owner. If the current directory disappears, navigation returns to the nearest surviving ancestor. Retargeting a root symlink defers live merging until the final tree is ready; marks outside the new root are cleared.

Percentages use the current directory’s filtered total in the browser and the All users/groups total in the owner panel. Search and hiding files do not change the denominator. Percentages follow allocated/apparent mode; incomplete or scanning totals show `…`.

If a runner change prevents a tagged release from building, dispatch the build workflow from `main` with `release_tag` set to the existing version tag. This rebuilds the tagged source using the current workflow without moving the tag. Published releases are never overwritten.

## Optional browser companion: zhandu-vis

[zhandu-vis](../zhandu-vis/README.md) is an independent executable in this repository. It opens your saved scans in a local browser dashboard with **cushioned treemap, sunburst, icicle, circle packing, Voronoi treemap, Sankey, age–size scatter, and Hilbert map** lenses.

Install or upgrade the companion without Cargo/Rust:

**macOS / Linux** (Intel/x64 or ARM64):

```sh
curl -fsSL https://raw.githubusercontent.com/zhanxw/zhandu/main/zhandu-vis/install.sh | sh
```

**Windows x64** (PowerShell):

```powershell
irm https://raw.githubusercontent.com/zhanxw/zhandu/main/zhandu-vis/install.ps1 | iex
```

Run the same command again to upgrade to the latest stable companion release. Stop the viewer before upgrading. Downloads are checksum-verified before replacement. macOS/Linux installs to `~/.local/bin` (add it to PATH if needed); Windows installs to `%LOCALAPPDATA%\zhandu-vis\bin` and updates your user/current PowerShell PATH. No administrator access is needed. Linux requires glibc 2.35+ (x64) or 2.39+ (ARM64).

See [installation options](../zhandu-vis/README.md#install-and-run) for version pinning with `ZHANDU_VIS_VERSION`, custom destinations with `ZHANDU_VIS_INSTALL_DIR`, and manual downloads. These installers upgrade only the companion; the terminal program keeps its separate installer.

With Rust installed, use `cargo install zhandu-vis --locked`. Then run:

```sh
zhandu-vis
```

For a repository checkout, use `cargo install --locked --path zhandu-vis` instead. Rust 1.89+ is required for source builds; Node.js is not needed to build or run the companion.

Run `zhandu-vis PATH` to create a first scan automatically, or finish a scan in zhandu first. The viewer discovers the default database and offers saved roots, allocated/apparent size, and user/group ID or SID filters. Click directories to explore and use breadcrumbs to go back. Use `zhandu-vis --database PATH` for a custom cache, or `--no-open` to print the local URL without opening a browser.

Localhost (`127.0.0.1`) remains the default. For access from another computer on a trusted network:

```sh
zhandu-vis --host 0.0.0.0 --port 6174 --no-open
```

Open `http://SERVER_IP:6174/#TOKEN` on the other computer, using the token printed by the viewer. All data APIs retain token authentication. The built-in server uses unencrypted HTTP; see the [remote-access guide](../zhandu-vis/README.md#remote-access-and-bind-addresses) for SSH tunneling and IPv6 details.

The viewer reads the source cache without modifying it directly; automatic rescans run in a separate zhandu process. All indexing and filtering run in a private temporary database. Small entries are grouped as **Other**, preserving their bytes in totals; only a bounded number of shapes reach the browser. The scatter lens reads live timestamps for at most 512 large files on two viewer-owned workers. No code or dependencies are added to zhandu's scanning path, although simultaneously running processes still share machine resources.

Local synthetic tests with **one million files** imported in **4.1–4.9 seconds**, with approximately **74–76 MiB sampled peak viewer RSS**. These are macOS ARM64 measurements, not cross-platform guarantees; see the [methodology and limits](../zhandu-vis/BENCHMARK.md).

The viewer now starts with **progressive previews of the largest 512 files found so far**, updating in the background as it imports the saved cache. Pause/resume visual updates without stopping the import, or switch to **All entries (grouped)** for full totals. Early percentages are labeled as a share of processed bytes; final rankings cover the selected directory and owner filter. Scatter shows cached file sizes immediately in an age-pending area, then adds ages individually while indexing continues. Click a pending point to prioritize it; timestamp counts are shown separately from indexing progress. Recent timestamps are reused for 60 seconds; **Refresh timestamps** forces new reads. Timestamp enrichment runs separately, and zhandu's scanner is unchanged.

See the [viewer guide](../zhandu-vis/README.md) for lens meanings, cache compatibility, controls, performance limits, and build/test instructions. [Companion CI](https://github.com/zhanxw/zhandu/actions/workflows/vis.yml) covers Linux, macOS, and Windows separately from the terminal program.

## Headless cache updates

With zhandu 0.8.0 or newer, update the saved scan without a terminal:

```sh
zhandu /path/to/directory --scan-only
```

The command exits after saving the snapshot. It uses the normal cache, scan exclusions,
filesystem boundary options and journal refresh where supported. Progress goes to stderr.
Use `--cache-db PATH` for a custom database and `--no-journal` to force a full walk.
`--json` remains a fresh report and does not update the cache; it cannot be combined
with `--scan-only`. Exit codes: 0 complete, 2 incomplete, 1 failure, 130 cancelled.
Incomplete scans retain the previous complete snapshot; cancelled scans do not replace it.
Concurrent headless scans for the same database/root/options are rejected by an OS file lock.
Small `.scan-*.lock` files beside the database can remain after exit; the OS lock is released.

Run it from a scheduler or append `&` in a Unix shell. The viewer detects committed
snapshot updates every five seconds and keeps the old graph visible until its replacement
is ready. Directory navigation is restored by path, falling back to a surviving ancestor.

The viewer automatically refreshes the last viewed root when its latest completed scan
is more than one hour old. Cached graphs stay usable and update after the scan finishes.
Partial checkpoints do not reset freshness. The scheduler runs in the server, independently
of browser polling; it never scans every historical root. Install zhandu 0.8.0+ on PATH or
beside the viewer. Missing scanners produce a helpful message without blocking browsing.

```sh
zhandu-vis                         # automatic refresh after one hour
zhandu-vis --rescan-after 6h        # customize the age threshold
zhandu-vis --no-auto-rescan         # saved-snapshot browsing only
zhandu-vis --scanner /path/to/zhandu
```

Use **Pause scheduling** to pause scheduling, or **Scan now** to refresh now.
Pausing does not cancel an active scan. One child scan runs at a time; failures and partial
scans retry after five minutes. Existing headless scan locks prevent duplicate scans for
identical root/database/options. The server scans the saved root with its original exclusions
and filesystem boundary; visual owner/size filters do not change that scope. Stopping the
viewer stops its child scan. Remote listeners retain token authentication and can scan only
saved roots. For manual-only behavior use `--no-auto-rescan --allow-rescan`.

See the [viewer refresh guide](../zhandu-vis/README.md#refreshing-disk-usage) for details.
