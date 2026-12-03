# Large-cache validation

Measured locally on macOS ARM64 with Rust 1.97.1, optimized release build, December 3, 2026. Each row is one synthetic run, not a statistical comparison or a filesystem scan-speed benchmark.

| Fixture | Import + first view | Navigate | Change owner | Large-file selection | Sampled peak viewer RSS | Hierarchy JSON |
|---|---:|---:|---:|---:|---:|---:|
| 1,000,000 files / 1,000 directories | 4.909 s | 0.054 s | 2.136 s | 0.116 s | 74.39 MiB | 51,069 bytes |
| 1,000,000 files / 1 directory | 4.124 s | 0.001 s | 1.478 s | 0.058 s | 75.98 MiB | 5,167 bytes |

The first fixture produced 314 hierarchy nodes including synthetic Other entries; the flat fixture produced 28. Both file views returned exactly the maximum 512 file records. The source database's SHA-256 remained unchanged.

An initial implementation maintained two ranking indexes during every owner-filter update. That took 20.749 seconds on the 1,000-directory fixture. Dropping and rebuilding these **private** indexes reduced the observed time to 2.136 seconds. These development runs are single observations; do not interpret them as a controlled speedup benchmark.

## Method

```sh
cargo build --locked --release --manifest-path zhandu-vis/Cargo.toml
python3 zhandu-vis/scripts/benchmark.py zhandu-vis/target/release/zhandu-vis --files 1000000
python3 zhandu-vis/scripts/benchmark.py zhandu-vis/target/release/zhandu-vis --files 1000000 --directories 1
```

The script creates a new schema-v3 cache with a long-tailed size distribution and three user IDs, launches the viewer, imports the root, navigates to a child, filters one user, then requests the largest files. It checks display limits and source immutability. Memory is the viewer process's RSS sampled using `ps` every 100 ms; short peaks can be missed. It excludes Python and browser memory. Polling granularity is 50 ms, so very short timings are approximate.

These are warm local-disk SQLite measurements. They do **not** establish Windows/Linux performance, cold-cache behavior, live timestamp latency, or zero contention when zhandu and the viewer run concurrently. The temporary index consumes disk space proportional to entry count. Owner changes still require an O(entries) pass; navigation does not load all entries into browser memory.

## Other verification

- Rust tests cover exact filtered totals, hard-link accounting already present in cached sizes, grouping, source immutability, malformed paths/schema, and rejecting a snapshot replaced between import batches.
- JavaScript tests cover Hilbert adjacency/coverage, exact tile allocation, weighted-layout limits, and preservation of grouped bytes.
- Headless Chromium renders all eight lenses, verifies finite geometry, directory navigation, owner/metric controls, page reload, mobile width, authentication/origin rejection, and absence of external asset requests.
- A separate end-to-end smoke test used the real zhandu executable to scan a temporary directory containing a hard link, symlink, regular file, and empty directory. Viewer totals matched the actual cache: 16,384 allocated bytes and 16,747 apparent bytes in that run. Live timestamps were retrieved separately, and the cache remained unchanged.
- A dedicated GitHub Actions workflow builds/tests the companion on Linux, macOS, and Windows. Browser and million-file checks run on Linux. See the [companion workflow](https://github.com/zhanxw/zhandu/actions/workflows/vis.yml) for remote CI results; the timings above remain local macOS measurements.

## Progressive preview responsiveness

A local macOS ARM64 release-build run on December 3, 2026, using 1,000,000 files across 1,000 directories, produced the first API preview in **0.031 s**, the completed top-512 view in **4.385 s**, and five observed preview revisions. The slowest measured HTTP request was **0.024 s**, including polling results and listing snapshots during background import. This is one synthetic warm-storage run, not a latency guarantee or a before/after speedup claim; browser startup/rendering is excluded.

`test_progressive.py` verifies the final 512 IDs against an independent SQLite ranking, exact scope totals, bounded previews, cancellation of a superseded import, and an unchanged source database. The separate `web/progressive-test.mjs` uses a million-file fixture to check a visible chart before completion, lens switching during import, pause/resume while processing continues, and switching to all-entry totals. Existing browser tests still exercise all eight lenses. Slow or hung network filesystem metadata calls are not simulated by these measurements.
