# zhandu-vis guide

A separate browser companion for zhandu. Eight lenses explore saved disk-usage scans with directory navigation, user/group filters, and allocated/apparent sizes. Viewing existing caches remains read-only. Automatic filesystem rescans use a separate zhandu 0.8.0+ process; no scanning logic runs in the viewer.

[![Terminal and eight-lens browser introduction](https://raw.githubusercontent.com/zhanxw/zhandu/main/docs/demo/zhandu-intro.gif)](https://github.com/zhanxw/zhandu/raw/refs/heads/main/docs/demo/zhandu-intro.mp4)

[Watch the 14-second introduction](https://github.com/zhanxw/zhandu/raw/refs/heads/main/docs/demo/zhandu-intro.mp4). Synthetic sample data; file sizes are illustrative.

[GitHub release and binaries](https://github.com/zhanxw/zhandu/releases/tag/zhandu-vis-v0.3.0) · [crates.io](https://crates.io/crates/zhandu-vis)

[![Headless scan and automatic refresh](https://raw.githubusercontent.com/zhanxw/zhandu/main/docs/demo/zhandu-refresh.gif)](https://github.com/zhanxw/zhandu/raw/refs/heads/main/docs/demo/zhandu-refresh.mp4)

[Watch automatic refresh (14 seconds)](https://github.com/zhanxw/zhandu/raw/refs/heads/main/docs/demo/zhandu-refresh.mp4): headless scan, updated results, full paths, and pause/resume. Synthetic sample files; playback is condensed for the introduction.

## Install and run

Install or upgrade without Cargo/Rust:

**macOS / Linux** (Intel/x64 or ARM64):

```sh
curl -fsSL https://raw.githubusercontent.com/zhanxw/zhandu/main/zhandu-vis/install.sh | sh
```

**Windows x64** (PowerShell):

```powershell
irm https://raw.githubusercontent.com/zhanxw/zhandu/main/zhandu-vis/install.ps1 | iex
```

Run the same command again to upgrade to the latest stable **companion** release. Stop the viewer before upgrading, especially on Windows. Both installers verify the release SHA-256 checksum and executable version before replacing an existing installation. No administrator access is required.

macOS/Linux installs to `~/.local/bin`; if needed, add `export PATH="$HOME/.local/bin:$PATH"` to `~/.zshrc` or `~/.bashrc` and run it in the current terminal. Windows installs to `%LOCALAPPDATA%\zhandu-vis\bin` and adds it to the user and current PowerShell PATH. Set `ZHANDU_VIS_INSTALL_DIR` to customize the destination (custom Windows destinations do not change PATH).

To pin a version instead of installing the latest:

```sh
curl -fsSL https://raw.githubusercontent.com/zhanxw/zhandu/main/zhandu-vis/install.sh | ZHANDU_VIS_VERSION=v0.1.0 sh
```

```powershell
$env:ZHANDU_VIS_VERSION='v0.1.0'; irm https://raw.githubusercontent.com/zhanxw/zhandu/main/zhandu-vis/install.ps1 | iex
```

Unset `ZHANDU_VIS_VERSION` before upgrading to the latest (`unset ZHANDU_VIS_VERSION` in a Unix shell; `Remove-Item Env:ZHANDU_VIS_VERSION` in PowerShell). Full tags such as `zhandu-vis-v0.1.0` are also accepted. Latest-version discovery uses the GitHub API; if it is rate-limited, retry later or pin a known version.

Prebuilt targets: Linux x64 (glibc 2.35+) and ARM64 (glibc 2.39+), macOS Intel and Apple Silicon, and Windows x64. Alpine/musl and other Windows architectures need a source build. You can also [download an archive manually](https://github.com/zhanxw/zhandu/releases/tag/zhandu-vis-v0.3.0). The terminal program and companion have separate installers and upgrade independently.

Alternatively, install or upgrade with Rust 1.89+:

```sh
cargo install zhandu-vis --locked
```

Start the viewer after completing a scan with zhandu:

```sh
zhandu-vis
```

For a source checkout:

```sh
git clone https://github.com/zhanxw/zhandu.git
cd zhandu
cargo install --locked --path zhandu-vis
```

The browser opens automatically. The platform's default zhandu cache is discovered automatically:

- macOS: `~/Library/Caches/zhandu/scans.sqlite3`
- Linux: `$XDG_CACHE_HOME/zhandu/scans.sqlite3`, or `~/.cache/zhandu/scans.sqlite3`
- Windows: `%LOCALAPPDATA%\zhandu\scans.sqlite3`

```sh
zhandu-vis --database /path/to/scans.sqlite3
zhandu-vis --no-open --port 6174
```

Run `zhandu-vis PATH` to create the first scan automatically, or run `zhandu PATH --scan-only` first. The viewer supports current **schema versions 2, 3 and 4**, on the OS that produced the cache. Unsupported versions are rejected without migrations. The default bind address is `127.0.0.1` (localhost), with an available port chosen automatically. The complete printed URL contains a per-launch access token; browser reloads retain it for the current tab, and use that URL when opening another tab. No frontend CDN, Node.js installation, or network access is needed at runtime or for a normal Cargo build.

## Remote access and bind addresses

The default is local access only. To listen on all IPv4 interfaces:

```sh
zhandu-vis --host 0.0.0.0 --port 6174 --no-open
```

On another computer, open `http://SERVER_IP:6174/#TOKEN`, replacing `SERVER_IP` with the server's reachable IP or hostname and `TOKEN` with the full token printed at startup. **Keep the token when changing the address.** `0.0.0.0` is a bind address, not an address to enter on the remote computer. The printed browser URL uses `127.0.0.1` for local access; without `--no-open`, that local URL still opens automatically on the server.

`--host` accepts an IPv4 address, an IPv6 address, or `localhost` (equivalent to `127.0.0.1`):

```sh
zhandu-vis --host 192.168.1.20 --port 6174 --no-open
zhandu-vis --host :: --port 6174 --no-open
```

For IPv6, use bracketed browser addresses, for example `http://[2001:db8::20]:6174/#TOKEN`. IPv6 wildcard dual-stack behavior depends on the operating system; use `0.0.0.0` when IPv4 access is required. Firewalls must permit the chosen port.

Every data API still requires the per-launch bearer token. Network listeners accept valid server IP/hostname authorities on the listening port, and requests with an Origin header must match the request's HTTP origin. There is no permissive CORS setting. The token grants access to scan paths and ownership data; it is not a multi-user account system. All tabs share one viewer worker/current result.

The built-in server uses **unencrypted HTTP**. Use direct binding on a trusted network, or keep the default bind and use SSH for remote access:

```sh
# On the server:
zhandu-vis --no-open --port 6174

# On your computer:
ssh -L 6174:127.0.0.1:6174 user@server
```

Open the printed `http://127.0.0.1:6174/#TOKEN` URL on your computer. No `--host 0.0.0.0` is needed for the tunnel. TLS termination and forwarded-host/origin rewriting by reverse proxies are not configured automatically.

## Explore

1. Choose a saved scan, size measure, and optional user/group ID or SID. The default scope is **Largest 512 files**; choose **All entries (grouped)** for full directory totals. Owner suggestions show the top 200 by allocated bytes; any other ID can be entered manually.
2. Choose a lens. All lenses use the same directory and filter.
3. Once indexing finishes, click directories in a chart or the exact-size table. Use breadcrumbs to return to an ancestor.
4. Stale viewed roots refresh automatically after one hour. **Reload saved snapshot** only rereads the database; **Scan now** starts a scan now. Both preserve the current directory where it still exists.

### Progressive previews

The page displays the largest 512 regular files **found so far** after the first 4,096-entry batch, then updates roughly every 500 ms while a background worker imports the remaining cache. This is a preview of a saved scan, not a live filesystem scan. Startup latency still depends on cache/storage speed and path depth.

- **Preview** shows the processed entry count. Coverage is explicitly a share of processed bytes until the source pass completes; early rankings can change.
- **Largest 512 files** ranks by the selected allocated/apparent measure and owner filter. All eight lenses use this selection. Directory areas contain only selected file bytes; unselected files, symlinks, and directory overhead are excluded. Zero-byte entries are omitted.
- Hierarchy previews retain up to three ancestor directory levels for each selected file. Deeper paths are folded into leaf labels. The top-file hierarchy has at most 2,049 nodes; Voronoi and Sankey still group it to their smaller drawing budgets.
- **Pause graph updates** freezes the display while background work continues. **Resume** displays the newest available result. Lens controls work during import; directory navigation becomes available after indexing.
- After import and indexing, rankings cover the entire selected scope. Navigating into a directory recomputes its largest 512 files. **All entries (grouped)** restores full cached directory totals and the original bounded hierarchy; during a new import it also shows a clearly labeled top-file preview first.
- Scatter immediately plots every selected cached size in an **Age pending / unavailable** area, outside the age axis. Its size axis uses all selected sizes and stays stable as ages arrive. The displayed preview files are queued immediately, while import/indexing and navigation preparation continue. Selecting scatter on an existing preview enables timestamps without restarting import. A separate coordinator collects each completed lookup independently from two filesystem workers and publishes updates roughly every 250 ms; one slow file does not hold back completed lookups. It cannot block ordinary view queries. Superseded timestamp work is skipped between filesystem calls; an already-blocked filesystem call cannot be forcibly cancelled. One waiting metadata job is retained; newer requests replace obsolete pending work. Switching away from scatter immediately requests cached-size results and ignores late timestamp updates.
- Replacing a request cancels an obsolete import between batches. Private indexing/aggregation already in progress may still finish before the next request runs. Tabs still share one current result; this is not multi-session isolation.

The status line separates import/indexing progress from timestamp **ready / queued / reading / unavailable** counts. Workers read only the displayed selected files, largest first after applying the current metric and owner filter. Click a pending point to move it to the front of the waiting queue; active filesystem calls finish normally. As previews change, obsolete waiting entries are dropped, completed results for retained files are reused, and concurrency stays bounded to two calls across updates. The chart separately reports ready/pending/unavailable totals. Successful timestamps are reused for up to 60 seconds in a bounded, 2,048-entry session cache keyed by path and cached file identity. **Refresh timestamps** bypasses that cache; unavailable results are retried on the next request. Cached timestamps can be stale until expiry or explicit refresh. No timestamps are written to zhandu’s source database.

The hierarchy table lists selected directory/file totals; scatter and Hilbert list the selected files individually. Progress is provisional until validation/indexing completes; any import failure remains visible as an error.

| Lens | Meaning and limits |
|---|---|
| Topography | Rectangular area represents size; shaded cells distinguish regions. |
| Astrolabe | Concentric rings show directory depth. |
| Strata | Nested directories appear in horizontal levels. |
| Constellations | Nested circle areas represent size. |
| Cell Map | Weighted polygon areas approximate size; up to 40 leaves, with small regions grouped. Runs in a browser worker with an 8-second timeout. |
| Storage River | Directory-to-child flows, respecting the selected owner. Up to 40 terminal flows; tiny entries are grouped. This is a hierarchy flow, not a filesystem event history. |
| Fossils & Dust | Up to 512 largest regular files within the selected subtree. Saved sizes versus **live** modification times; two separate metadata workers. Pending and unavailable ages remain visible in a separate area at their cached sizes; ready files move onto the age axis. Modification age does not establish that a file is unused. |
| Block Tapestry | 4,096 equal-byte tiles allocated among up to 512 large files plus Other, ordered by filename. Quantized area; not physical disk-block locations. |

The table provides exact cached sizes for the selected scope even where layout areas are approximate. Colors identify entries, not owners or age. IDs and their colors are stable within the imported snapshot, not necessarily across new scans. Snapshot errors are prominently labeled; a viewer cannot recover bytes absent from the scan.

## Keeping zhandu fast

This is an **independent Cargo package** with its own lockfile and build output. Installing or running zhandu does not build, start, or load the viewer. The viewer is not linked into the main executable and adds no scanner dependencies.

The viewer opens the source SQLite database **read-only**, copies 4,096 entries at a time into a private temporary database, and closes the source after import. Each source read transaction is limited to one batch; imports yield between batches and verify snapshot generation to avoid mixing scans. If a snapshot changes during import, the old graph remains usable; periodic snapshot checks retry the import.

All indexing, owner filtering, aggregation, sorting, and visualization queries use the private copy. Ctrl-C interrupts active SQLite work and cancels pending requests, waiting at most 250 ms for the data worker. The private copy is normally removed during shutdown; temporary files can remain if a worker cannot finish within that grace period or after forced termination. The viewer does not create indexes, change journal mode, or migrate the source cache.

One background data worker handles imports and queries; the request queue retains only the newest waiting job, replacing obsolete pending work rather than returning “Viewer busy.” The HTTP loop remains responsive. Only the scatter lens requests live filesystem metadata, for at most 512 selected files on two workers managed independently of the data worker. It does not perform a second filesystem walk. Paths replaced with symlinks are skipped; metadata is best-effort and can change during access. Unix inode/device identity is checked; Windows timestamps lack that identity check.

There is **no added work in zhandu's scanning path**. As separate processes, both programs still share CPU, RAM, and disk bandwidth. For strict performance measurements, run the viewer after zhandu finishes. Network filesystems may make live timestamp reads slow even with two workers.

## Millions of entries

- Imports stream into a disk-backed SQLite index with an 8 MiB page-cache target; they do not construct an in-memory full file tree.
- In **All entries (grouped)** mode, browser hierarchy responses contain at most 300 selected child entries plus synthetic Other nodes (under 603 nodes), with three levels and at most 24 children expanded per directory.
- In **All entries (grouped)** mode, omitted bytes remain in Other totals. Very small files need not receive individual marks.
- Parent/size indexes make navigation bounded. Changing owner requires a full private re-aggregation; progress is shown, and ranking indexes are rebuilt in bulk.
- Import time and temporary disk space scale with entry count. The display budget does not eliminate the need to read the source entries once.
- File lenses rank within the whole selected subtree on the server, then send at most 512 records. Missing timestamps are explicitly reported.

See [BENCHMARK.md](BENCHMARK.md) for measurements and limitations.

## Development and verification

```sh
cargo test --locked --manifest-path zhandu-vis/Cargo.toml
cargo clippy --locked --manifest-path zhandu-vis/Cargo.toml --all-targets -- -D warnings
cargo build --locked --release --manifest-path zhandu-vis/Cargo.toml
npm ci --prefix zhandu-vis/web
npm test --prefix zhandu-vis/web
node zhandu-vis/web/browser-test.mjs
node zhandu-vis/web/progressive-test.mjs
cargo build --locked --manifest-path zhandu-vis/Cargo.toml
VIS_BINARY="$PWD/zhandu-vis/target/debug/zhandu-vis" node zhandu-vis/web/responsiveness-test.mjs
VIS_BINARY="$PWD/zhandu-vis/target/debug/zhandu-vis" node zhandu-vis/web/scatter-test.mjs
VIS_BINARY="$PWD/zhandu-vis/target/debug/zhandu-vis" node zhandu-vis/web/preview-timestamps-test.mjs
python3 zhandu-vis/scripts/test_progressive.py zhandu-vis/target/release/zhandu-vis
python3 zhandu-vis/scripts/test_network.py zhandu-vis/target/release/zhandu-vis
python3 zhandu-vis/scripts/benchmark.py zhandu-vis/target/release/zhandu-vis --files 1000000
```

The browser test needs Playwright Chromium (`cd zhandu-vis/web && npx playwright install chromium`); `VIS_BROWSER` can select an existing browser executable. `VIS_BINARY` overrides the viewer executable; `VIS_SCREENSHOTS` saves screenshots. Synthetic tests never scan your home directory.

The frontend bundle is checked in. To change visualization dependencies, update the pinned package manifest/lockfile, run `npm run build --prefix zhandu-vis/web`, and refresh `THIRD_PARTY_NOTICES.md`. D3 provides hierarchy and Sankey layouts; d3-voronoi-treemap provides weighted polygon layout. No Getael source code was copied.

## Demo production

The introduction combines the existing terminal recording with a real browser walkthrough of all eight lenses, an owner filter, and directory navigation. See [recording and composition instructions](../docs/demo/README.md). It uses only synthetic data, without revealing personal filesystem contents.

The responsiveness regression uses a debug-only metadata delay to verify lens switching while filesystem workers are occupied, latest-request replacement, and rejection of stale results. Release binaries contain no delay hook.

## Refreshing disk usage

The viewer checks for newer committed snapshots every five seconds while visual updates
are enabled. It imports the replacement into a new private database while retaining the
current graph. Navigation is restored by directory path (or the nearest surviving ancestor),
not by node ID. Size measure, owner filter and selected lens are retained. Incomplete
snapshots are labeled; the previous complete snapshot remains selectable.

Run `zhandu PATH --scan-only` to update the shared cache without a terminal. With a custom
database, use matching `zhandu --cache-db PATH` and `zhandu-vis --database PATH` options.
**Reload saved snapshot** rereads the cache; it does not walk the filesystem.

Automatic refresh is enabled by default with a one-hour threshold:

```sh
zhandu-vis                         # refresh stale viewed roots after one hour
zhandu-vis --rescan-after 6h        # use a longer interval for large/network roots
zhandu-vis --no-auto-rescan         # browse saved scans only
zhandu-vis --scanner /path/to/zhandu
```

Durations accept positive integers with `s`, `m`, `h`, or `d` (bare values mean seconds),
up to 365 days. Install zhandu 0.8.0+ alongside the viewer or on PATH. Missing/outdated
scanners leave the graph usable with an installation hint; failures retry after five minutes.

A server worker checks the last selected saved root once per second, even when the
browser tab is backgrounded. It does not scan every historical root. The shared viewer
session has one selected root across tabs. Freshness uses the latest **completed, error-free**
scan for that root and its saved options; partial or interrupted checkpoints never reset it.
The graph loads from cache immediately. A child `zhandu --scan-only` scans the full saved
root with its original exclusions and filesystem boundary, independently of visual filters.
The viewer reads its database directly in read-only mode; the scanner writes new snapshots.

Only one child scan runs at a time. zhandu's kernel lock rejects duplicate headless scans
for the same root/database/options across processes. Failed or partial scans wait five
minutes after completion before retrying; they retain the previous complete snapshot.
**Pause scheduling** pauses scheduling, not an already running scan. It is separate
from **Pause graph updates**. **Scan now** still works while scheduling is paused.
The page shows the last completed scan, next due time, and current scan outcome.

`--no-auto-rescan` disables both automatic and manual scanning; the compatibility flag
`--allow-rescan` re-enables only the manual button when combined with it. Stopping the
viewer stops its child scan; independent headless jobs are unaffected. Remote listeners
use the same default and token authentication. Browser requests select existing saved
roots only; no arbitrary path or shell command is accepted.

Full file paths are included in hover tooltips and native titles, including during previews.
Paths are computed from cached directory ancestry, without extra filesystem reads.

Lens names use a short title with a smaller technical subtitle:

| Name | Technical subtitle |
| --- | --- |
| Cell Map | Weighted Voronoi Treemap |
| Topography | Van Wijk 3D-Cushioned Treemap |
| Astrolabe | Zoomable Radial Sunburst |
| Strata | Icicle / Flame Cross-Section |
| Fossils & Dust | Age × Size Log-Scatter Plot |
| Block Tapestry | Hilbert Space-Filling Curve |
| Storage River | Alluvial / Sankey Flow Diagram |
| Constellations | Zoomable Circle Packing |

Version-4 caches and interrupted checkpoints are supported. Interrupted checkpoints are
explicitly labeled incomplete even with zero filesystem errors; they can mix stale and
fresh rows during an active TUI refresh. Headless scans commit at completion, without
periodic checkpoint copies; Ctrl-C retains the previous saved snapshot.

## First-run setup and compact scan controls

`zhandu-vis PATH` canonicalizes the supplied directory and limits the saved-scan menu to that root. If no saved scan exists and automatic scanning is enabled, it starts `zhandu --scan-only --cache-db DATABASE -- PATH` in a background process. This initial scan uses scanner defaults; to set exclusions, group filters, or filesystem boundaries, create the initial snapshot with zhandu yourself. A missing database without PATH opens setup guidance without scanning an arbitrary directory.

First-scan startup failures show an installation hint. Fix the scanner/path and restart the command; first-scan failures do not enter the scheduled retry loop. `--no-auto-rescan` prevents this initial scan too. Corrupt or unsupported databases are rejected rather than overwritten.

The scan panel shows freshness, interval, **Scan now**, and **Pause scheduling**. Expand **Scan details and errors** for detailed status and **Reload saved snapshot**. Timestamp refresh appears only in Fossils & Dust. **Pause graph updates** remains separate from scan scheduling.

To install both programs in the same directory, pass `--with-scanner` to the Unix viewer installer, or set `ZHANDU_VIS_WITH_SCANNER=1` for either installer. The default remains viewer-only. Each download is verified and each binary is replaced separately; the pair is not an atomic update. The scanner installer must succeed before the viewer is replaced.
