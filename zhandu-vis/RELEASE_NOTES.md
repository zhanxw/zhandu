## zhandu-vis 0.4.0

- `zhandu-vis PATH` can create a first scan in the background and open its saved results automatically. Empty caches show setup guidance instead of terminating the viewer.
- Explicit combined installation: `install.sh --with-scanner` or `ZHANDU_VIS_WITH_SCANNER=1` installs/upgrades the scanner beside the viewer.
- Compact scan freshness controls separate filesystem scans, timestamp refresh, scheduling pauses and graph pauses.
- Shorter quick-start READMEs link to full guides and a slower captioned walkthrough.

**zhandu-vis 0.3.0** automatically refreshes stale viewed roots after one hour by default.

- `--rescan-after 6h` changes the threshold; `--no-auto-rescan` disables filesystem scanning.
- A server worker schedules a separate zhandu process, without blocking graph imports or relying on browser timers.
- Freshness uses completed error-free scans, never partial checkpoints. One child scan runs at a time; failed/partial scans retry after five minutes.
- Pause/resume automatic refresh separately from visual updates. Status shows last completed scan, due time, and errors with scanner installation guidance.
- Requires zhandu 0.8.0+ for rescans. Existing caches remain browseable without it. `--allow-rescan` is retained for manual-only use with `--no-auto-rescan`.
- Updated guides and introductory recordings show current lens names, full-path tooltips, background refresh, and controls.

**zhandu-vis 0.2.1** adds automatic saved-snapshot detection and an opt-in **Rescan filesystem** button (`--allow-rescan`, requires zhandu 0.8.0+). Updates retain the existing graph during import and restore directories by path. The scanner runs separately with the saved root/exclusions; viewing itself remains read-only.

Preview and completed file tooltips show full paths. Eight friendlier lens names have smaller technical subtitles, and the browser has a new SVG favicon.

**zhandu-vis 0.1.3** starts timestamps for the displayed preview files before indexing finishes.

- Selecting Age–size scatter on a preview enables timestamp workers immediately without restarting import or waiting for full directory indexing/aggregation.
- Timestamp scheduling follows the current displayed selection. Larger files are queued first; click a pending point to prioritize it when a worker slot opens.
- Completed lookups are retained as the preview changes and when the fully indexed view replaces it. Obsolete waiting files are removed. Two filesystem calls remain the maximum across updates.
- Indexing/navigation progress and timestamp ready/queued/reading/unavailable counts are separate. The page no longer claims that timestamp reads have started while it is only preparing paths.
- New browser tests deliberately hold indexing open and verify timestamp arrivals, click priority, invalid-priority rejection, retained results, and responsive lens switching. Test delays exist only in debug builds.
- Existing immediate size previews, 60-second timestamp cache, explicit refresh, and prompt Ctrl+C are retained. zhandu’s scanner and source cache remain unchanged.

## Install or upgrade

macOS / Linux:

```sh
curl -fsSL https://raw.githubusercontent.com/zhanxw/zhandu/main/zhandu-vis/install.sh | sh
```

Windows x64 (PowerShell):

```powershell
irm https://raw.githubusercontent.com/zhanxw/zhandu/main/zhandu-vis/install.ps1 | iex
```

Restart the viewer and open its newly printed URL after upgrading. With Rust installed: `cargo install zhandu-vis --locked`.

Binaries cover Linux x64/ARM64, macOS Intel/Apple Silicon, and Windows x64, with SHA-256 checksums. Linux requires glibc 2.35+ on x64 or 2.39+ on ARM64. The terminal program keeps its separate latest release.
