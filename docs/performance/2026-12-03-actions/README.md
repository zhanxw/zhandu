# Linux and Windows paired benchmarks — December 3, 2026

Measured on native GitHub-hosted x86-64 runners in [Actions run 47114649716](https://github.com/zhanxw/zhandu/actions/runs/47114649716). Each platform builds and measures both revisions on the same VM, using the same Rust toolchain and fixture. These are comparisons within each platform; the Linux and Windows VMs have different processors and memory-accounting APIs.

- Before: [`1c4c5b5`](https://github.com/zhanxw/zhandu/commit/1c4c5b5ad5dceff7846e60f15adbb8e9dd768080).
- After: [`9f88ad9`](https://github.com/zhanxw/zhandu/commit/9f88ad99b0df2023e7ce7e58e7124733fedd40c1).
- Harness: [`cc8f946`](https://github.com/zhanxw/zhandu/commit/cc8f946), [workflow](../../../.github/workflows/benchmark.yml), [Python driver](../../../scripts/benchmark_actions.py).
- Linux: Ubuntu 22.04, ext4, Intel Xeon Platinum 8573C, four logical CPUs.
- Windows: Windows Server 2022, NTFS, AMD EPYC 7763, four logical CPUs. Both platforms used Rust 1.100.1; exact toolchain and filesystem data are included in the raw reports.

## Findings

Linux shows repeatable speed improvements in these fixtures and lower peak RSS. The nested layout benefits most. Windows primarily benefits from lower peak working set; changes close to 1.00× are small and should not be treated as an established speed gain. At eight workers, Windows CLI medians were 0.1–0.6% slower; four-worker CLI medians were 1.2–1.7% slower. Windows live-consumer elapsed-time medians fell by about 0.2–3.1%. These small changes are reported without claiming statistical significance. Its CLI peak working set fell by 5.3–8.6% at eight workers. The Windows metadata backend was not replaced by the optimization.

The tables below use eight workers to match the earlier macOS comparisons. Both runners expose four logical CPUs; four workers are faster than eight for the optimized Linux nested CLI scan. Complete 1/4/8-worker CLI results are included below. Automatic thread selection is not benchmarked separately.

## CLI scans, eight workers

| Platform / layout | Before (ms) | After (ms) | Speedup | Before peak (MiB) | After peak (MiB) |
|---|---:|---:|---:|---:|---:|
| Linux / wide | 35.0 | 31.9 | 1.10× | 16.74 | 15.16 |
| Linux / siblings | 26.1 | 22.5 | 1.16× | 16.12 | 14.88 |
| Linux / nested | 52.4 | 37.8 | 1.39× | 14.75 | 13.62 |
| Windows / wide | 438.0 | 440.4 | 0.99× | 16.75 | 15.87 |
| Windows / siblings | 397.3 | 399.8 | 0.99× | 16.53 | 15.20 |
| Windows / nested | 484.9 | 485.4 | 1.00× | 15.71 | 14.36 |

## Fresh live consumer, eight workers

| Platform / layout | Before (ms) | After (ms) | Speedup | Before peak (MiB) | After peak (MiB) |
|---|---:|---:|---:|---:|---:|
| Linux / wide | 37.3 | 32.6 | 1.14× | 30.47 | 27.12 |
| Linux / siblings | 27.0 | 22.7 | 1.19× | 24.56 | 22.72 |
| Linux / nested | 60.5 | 39.5 | 1.53× | 25.62 | 23.25 |
| Windows / wide | 435.6 | 434.5 | 1.00× | 24.68 | 21.30 |
| Windows / siblings | 404.1 | 401.8 | 1.01× | 23.95 | 21.41 |
| Windows / nested | 489.2 | 485.9 | 1.01× | 22.76 | 20.45 |

## Cached-preview live consumer, eight workers

| Platform / layout | Before (ms) | After (ms) | Speedup | Before peak (MiB) | After peak (MiB) |
|---|---:|---:|---:|---:|---:|
| Linux / wide | 46.4 | 41.5 | 1.12× | 35.03 | 33.73 |
| Linux / siblings | 39.5 | 33.8 | 1.17× | 30.52 | 28.06 |
| Linux / nested | 81.2 | 48.8 | 1.66× | 29.70 | 28.60 |
| Windows / wide | 452.4 | 446.0 | 1.01× | 28.86 | 26.25 |
| Windows / siblings | 414.3 | 405.9 | 1.02× | 29.30 | 27.25 |
| Windows / nested | 512.2 | 496.1 | 1.03× | 27.88 | 25.37 |

## Method and limits

Each fixture has 30,000 regular files containing 4 KiB of data, with one real owner/group. Layouts are one wide folder; 300 sibling folders with 100 files each; and a chain of 60 folders with 500 files each. The shorter nested names keep Windows paths below legacy path-length limits. Fixture creation and deletion are outside the measurements.

Timing uses seven warm-cache runs per configuration after an explicit warmup, in deterministically randomized order. Memory uses three additional executions in randomized order. Tables show medians; raw reports retain every sample, executable SHA-256 hash, exact commit, hardware, toolchain and filesystem details. No system caches are flushed. Both versions' accounting must match on every run (including complete status, counts, sizes and ownership); Windows process-local owner IDs are normalized to stable SIDs.

CLI timing includes process startup, scanning, aggregation and JSON serialization, using `--json --numeric-ids --threads N`. Live timing uses the identical Rust test harness on both revisions, consuming bounded updates into a preview while the scanner builds the authoritative tree. The harness verifies live totals and owner maps against the final result. It excludes the initial reference scan from timing, but lifetime peak memory includes that reference scan. Cached mode includes preview indexing and full metadata refresh. These live measurements exclude terminal painting and SQLite loading/writing; they are not full TUI startup timings.

Linux memory is [GNU `time`](https://www.gnu.org/software/time/manual/time.pdf)'s child maximum resident-set size (`%M`, converted from KiB). Using a small native wrapper prevents Python launcher's resident memory from setting a floor on the measured child peak. Windows memory is the kernel's lifetime `PeakWorkingSetSize`, queried inside the running process before exit using [GetProcessMemoryInfo](https://learn.microsoft.com/en-us/windows/win32/api/psapi/nf-psapi-getprocessmemoryinfo). The small benchmark-only Windows hook is injected identically into both checkouts. The hook is inactive in timing runs, and its memory query/output occurs outside the live timing interval. Product source on `main` is not instrumented. Linux RSS and Windows working-set figures should be compared within their respective platforms.

An initial run ([47113831036](https://github.com/zhanxw/zhandu/actions/runs/47113831036)) exposed a Python-launcher floor in the Linux `wait4` peak measurements. Those Linux memory numbers are discarded. All tables here use the corrected run, including a repeated Windows measurement. Raw benchmark-only source patches and the memory hook are also available in that run's downloadable artifacts.

These are small warm-cache fixtures on shared hosted VMs, not cold-cache, HDD, network-storage, multi-owner or million-file benchmarks. Timing variation and scheduler noise matter, particularly for small Windows differences. The results do not establish ARM performance or journal-based refresh gains.

## Full CLI worker comparisons and raw samples

- [Linux summary](linux/summary.md), [Linux raw JSON](linux/results.json).
- [Windows summary](windows/summary.md), [Windows raw JSON](windows/results.json).

To repeat, run **Paired scanner benchmarks** from the repository's Actions tab, or:

```sh
gh workflow run benchmark.yml --repo zhanxw/zhandu --ref main \
  -f baseline=1c4c5b5ad5dceff7846e60f15adbb8e9dd768080 \
  -f candidate=9f88ad99b0df2023e7ce7e58e7124733fedd40c1
```

The workflow publishes raw results and Markdown summaries as `benchmarks-ubuntu-22.04` and `benchmarks-windows-2022` artifacts, and prints tables in the Actions job summaries.
