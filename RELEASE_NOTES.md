**zhandu v0.8.0** adds `--scan-only`: update the SQLite scan cache without a terminal, using existing scan/journal behavior. Progress goes to stderr; exit codes distinguish complete, partial, failed and cancelled scans. Duplicate headless refreshes are locked per database/root/options. Failed and cancelled refreshes retain the previous snapshot.

Also includes the newly merged TUI checkpoint support: periodic partial saves and save-on-cancel, preserving the previous complete scan. Cache schema upgrades to version 4; upgrade the companion to 0.2.0 to read it. Headless scans save at completion.

Install or upgrade: `curl -fsSL https://raw.githubusercontent.com/zhanxw/zhandu/main/install.sh | sh` (macOS/Linux), or `irm https://raw.githubusercontent.com/zhanxw/zhandu/main/install.ps1 | iex` (Windows PowerShell).

**zhandu v0.7.0** improves scanner performance and memory use while preserving user/group accounting and deterministic hard-link attribution.

- Batch live ownership updates by owner before propagating totals to ancestor directories, including cached-preview refreshes.
- Read regular-file metadata in bulk on macOS, including UID/GID, with a portable fallback. Unix fallback reads resolve filenames relative to an open parent directory.
- Reduce empty owner-map storage: the measured node size falls from 224 to 184 bytes. Directory owner maps allocate lazily.
- Choose workers conservatively: macOS performance cores when available, at most two workers on macOS non-local mounts and detected Linux rotational disks, and an eight-worker ceiling. `--threads` overrides automatic selection.
- Avoid ownership updates for unchanged cached metadata. Cache refresh still validates every entry; journal-based subtree skipping is not included.
- Provide repeatable Linux/Windows GitHub Actions benchmarks, raw samples, and one-line installers that also support upgrades.

### Measured results

Warm-cache fixtures with 30,000 files and eight workers:

- macOS CLI scans: **1.15–2.06× faster** across wide, sibling and nested layouts.
- Linux CLI scans: **1.10–1.39× faster**, with lower peak RSS. Nested cached live processing improved **1.66×**.
- Windows CLI speed: approximately unchanged (slightly slower medians), with **5–9% lower peak working set**. Live-consumer improvements were modest.

These are workload-specific measurements on the documented machines. Live-consumer timings exclude terminal rendering and SQLite I/O. See the [performance notes](https://github.com/zhanxw/zhandu/blob/v0.7.0/PERFORMANCE.md) and [Linux/Windows report](https://github.com/zhanxw/zhandu/blob/v0.7.0/docs/performance/2026-12-03-actions/README.md) for full methodology, memory results and limitations.

### Library API

`Node.owners` now uses `OwnerMap`, a lazily allocated map, instead of an inline `HashMap`. Library callers constructing nodes can use `Default::default()` or convert an existing map with `.into()`. This public type change is the reason for the minor-version bump.

### Install or upgrade

With Cargo (Rust 1.89 or newer):

```sh
cargo install zhandu --locked
```

Without Cargo, macOS/Linux:

```sh
curl -fsSL https://raw.githubusercontent.com/zhanxw/zhandu/main/install.sh | sh
```

Windows x64 PowerShell:

```powershell
irm https://raw.githubusercontent.com/zhanxw/zhandu/main/install.ps1 | iex
```

Run the same command again for future upgrades.

## Downloads

Choose the archive matching your OS and architecture, extract it, and run `zhandu` (`zhandu.exe` on Windows). Documentation and dependency licenses are included. Verify downloads with `SHA256SUMS`.

| Platform | Archive target |
| --- | --- |
| Windows x64 | x86_64-pc-windows-msvc (.zip) |
| Linux x64 (glibc 2.35+) | x86_64-unknown-linux-gnu (.tar.gz) |
| Linux ARM64 (glibc 2.39+) | aarch64-unknown-linux-gnu (.tar.gz) |
| macOS Intel | x86_64-apple-darwin (.tar.gz) |
| macOS Apple Silicon | aarch64-apple-darwin (.tar.gz) |

Windows uses file owner and primary-group SIDs, not ACL access groups. JSON includes persistent SID strings; numeric Windows owner IDs are process-local intern keys. Use account names or SIDs for command-line filters. Unreadable file metadata/security descriptors produce incomplete results. Reparse points, including junctions, are not traversed. NTFS is the primary Windows filesystem target; ReFS/FAT and network shares have not been validated.

The archives are not notarized or Authenticode-signed. All five native build/test jobs must succeed before the workflow publishes this release.
