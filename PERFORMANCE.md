# Scanner performance

Native Linux and Windows before/after speed and memory results are now recorded in [the GitHub Actions benchmark report](docs/performance/2026-12-03-actions/README.md). It includes all samples and 1/4/8-worker comparisons; the macOS measurements below remain separate.

## December 3, 2026: changes informed by dfdu

Reviewed [dfdu at b904121](https://github.com/jordond/dfdu/tree/b904121bb4032bb37d6ba7eb512d42e6fe622293). The measurements below compare zhandu against **zhandu commit `1c4c5b5ad5dceff7846e60f15adbb8e9dd768080`**, not against dfdu. Changes were developed in the recommended order:

1. **Batch live ownership updates.** Accumulate additions/removals by `(uid, gid)` within each live event, then visit ancestors once per batch. This applies to fresh scans and cached previews. Unchanged cached entries still receive fresh metadata reads but require no ownership updates. Multi-owner and directory-to-file transitions retain their accounting behavior.
2. **Native metadata reads.** macOS uses `getattrlistbulk` with a reusable 128 KiB buffer and explicitly requests UID/GID, device/inode, link count, logical size and allocated size. Regular files need no per-file stat when all attributes are present. Directories, symlinks, special files and incomplete records use descriptor-relative `statat`. Parsing checks lengths and offsets without unaligned pointer dereferences. Enumeration or parsing failure retries the directory with the portable reader before publishing any results. Unix fallback metadata reads are relative to an open parent descriptor. Windows retains its existing handle/security metadata implementation; this patch does not add MFT scanning or Linux raw `getdents64` blocks.
3. **Smaller file nodes.** Empty owner maps take one pointer instead of an inline hash-map header. On this ARM64 build, `Node` shrinks from 224 to 184 bytes (40 bytes, 17.9%). Directory maps allocate lazily. This does not claim dfdu's 56-byte node layout: zhandu still keeps per-owner totals, names, navigation and scan-completeness data. Peak RSS includes scan records, allocation overhead and other state, so it falls by less than 17.9%.
4. **Conservative automatic workers.** Keep the eight-worker ceiling. On macOS, use performance-core count when available and cap non-local mounts at two workers. On Linux, detected rotational devices use at most two workers, including partitions whose queue information lives on the parent device. Unknown storage and Windows retain the CPU-based default. `--threads` bypasses all automatic selection. These are conservative heuristics, not measured HDD/network optima.
5. **Journal-assisted scan skipping: deferred.** Full metadata validation remains the safe fallback. The existing cache has no durable volume journal checkpoint, gap/overflow detection or retained per-entry link metadata for incremental reconstruction. Directory mtime alone cannot detect in-place content or ownership changes; cached deduplicated hard links also cannot simply be reused after deletions. A future implementation needs platform journal adapters, transactional checkpoint storage, identity/permission validation, hard-link reconstruction, and gap/rename/ownership tests before unchanged subtrees can be trusted. No directories are skipped based on timestamps in this patch.

### Paired benchmarks

macOS ARM64, APFS temporary files, 30,000 regular files of 4 KiB per layout, seven repetitions after warmup, randomized order, no cache flushing. Same Rust toolchain and release settings for both revisions. Explicit eight-worker comparisons isolate scanner changes from automatic worker selection. CLI measurements include process startup, ownership aggregation and JSON output; peak RSS is a separate execution. Raw results, hashes, all samples and 1/4/8-worker measurements are in [docs/performance/2026-12-03](docs/performance/2026-12-03).

| Layout | Before | After | Speedup | Peak RSS, before → after |
| --- | ---: | ---: | ---: | ---: |
| One folder × 30,000 files | 63.4 ms | 55.2 ms | 1.15× | 22.0 → 20.2 MiB |
| 300 sibling folders × 100 files | 42.7 ms | 25.3 ms | 1.69× | 21.2 → 19.5 MiB |
| 100 nested folders × 300 files | 109.5 ms | 53.2 ms | 2.06× | 22.0 → 18.4 MiB |

All before/after JSON accounting fields matched; allocated totals also matched system `du`. At one worker, the wide-directory scan improved from 127.7 to 54.7 ms. These results show why metadata batching can matter more than adding threads.

The separate live harness runs the scanner and consumes bounded updates into a live tree, followed by authoritative tree construction. Cached mode includes preview indexing and metadata refresh, but excludes the initial fixture scan. It verifies final live totals/owners against the authoritative result. It does **not** measure terminal painting, SQLite loading/writing, or unchanged-subtree skipping.

| Live consumer workload | Before | After | Speedup |
| --- | ---: | ---: | ---: |
| 100 sibling folders × 300 files, fresh | 36.8 ms | 18.3 ms | 2.02× |
| 100 sibling folders × 300 files, cached | 45.6 ms | 22.2 ms | 2.05× |
| 100 nested folders × 300 files, fresh | 113.2 ms | 51.1 ms | 2.22× |
| 100 nested folders × 300 files, cached | 121.1 ms | 56.4 ms | 2.15× |

First live updates on these nested/sibling fixtures remained around 1 ms fresh and 6 ms with cached indexing. The bulk backend still drains a directory before scheduling children; a very wide directory can delay its first published update. Filesystem-cache state, layout and background load affect timings. Fixtures use one real owner; mixed-owner correctness is tested synthetically. Cold-cache, HDD, network, million-file and Linux/Windows timing improvements are not established by these measurements.

### Reproduce and validate

Save a baseline release binary before changing the checkout, then run:

```sh
cargo build --release --locked
python3 scripts/benchmark.py target/release/zhandu --baseline /path/to/before --directories 1 --files-per-dir 30000 --output benchmark-results/wide.json
python3 scripts/benchmark.py target/release/zhandu --baseline /path/to/before --directories 300 --files-per-dir 100 --output benchmark-results/siblings.json
python3 scripts/benchmark.py target/release/zhandu --baseline /path/to/before --directories 100 --files-per-dir 300 --deep --output benchmark-results/deep.json
```

For live benchmarks, build `src/scan_benchmark.rs` into each revision's library test executable with `cargo test --release --lib --no-run`. For the older revision, copy that harness into its `src` directory and append `#[cfg(test)] mod scan_benchmark;` to its `lib.rs`. Save both reported test executables. Then:

```sh
python3 scripts/benchmark_live.py /path/to/after-test-executable /path/to/before-test-executable --deep --output benchmark-results/live-deep.json
python3 scripts/benchmark_live.py /path/to/after-test-executable /path/to/before-test-executable --output benchmark-results/live-siblings.json
```

Validation includes the full Rust suite, Clippy with warnings denied, a release build, and real PTY smoke tests. New tests compare bulk records to ordinary metadata (including resource forks, sparse files, hard links, symlinks, Unicode/control names, and multiple buffer fills), reject malformed records, check mixed-owner batched updates against single-entry updates and recomputation, and exercise worker selection. The ignored performance harness is run explicitly by the benchmark script.

---

# Historical: performance changes inspired by parallel-disk-usage

Assessed and implemented October 27, 2026. Upstream source inspected at commit `c30e46f16478800d3304264fb9a49bebef9db5c6` (package version 0.24.0). Measurements below compare zhandu with its saved pre-change executable, not against a locally built pdu.

## What makes pdu fast

1. **Parallelize child entries, including files.** Its [tree builder](https://github.com/KSXGitHub/parallel-disk-usage/blob/c30e46f16478800d3304264fb9a49bebef9db5c6/src/tree_builder.rs) processes children through Rayon's parallel iterator and recursively constructs their subtrees. This exposes work even when a directory contains many files and few subdirectories. Our previous scanner parallelized directories but processed metadata within each directory sequentially.
2. **Keep metadata lifetimes short.** Its [filesystem adapter](https://github.com/KSXGitHub/parallel-disk-usage/blob/c30e46f16478800d3304264fb9a49bebef9db5c6/src/fs_tree_builder.rs) extracts required values, drops metadata promptly, and obtains child names from directory enumeration. This suggested avoiding retained full metadata objects and separate file-type queries in zhandu.
3. **Make optional work optional.** pdu's [hard-link option](https://github.com/KSXGitHub/parallel-disk-usage/blob/c30e46f16478800d3304264fb9a49bebef9db5c6/src/args.rs) is opt-in, while its [error-only reporter](https://github.com/KSXGitHub/parallel-disk-usage/blob/c30e46f16478800d3304264fb9a49bebef9db5c6/src/reporter/error_only_reporter.rs) avoids progress bookkeeping for successful entries. Thus, an unconstrained timing comparison can mix different accounting and reporting costs.
4. **Retain less tree data when only a shallow chart is needed.** The same tree builder sums descendants beyond its storage depth without retaining their child arrays. This reduces retained data for that display mode.
5. **Account for storage characteristics.** Its [thread selection](https://github.com/KSXGitHub/parallel-disk-usage/blob/c30e46f16478800d3304264fb9a49bebef9db5c6/src/app.rs) can choose one worker on detected HDD storage. More threads are not universally faster.

These are source-based explanations of available performance mechanisms, not an attribution of a measured percentage of pdu's speed to each mechanism.

## Applied in zhandu

Replaced the jwalk scheduler with a single fixed-size Rayon pool shared by directory jobs and file-metadata jobs. Directory tasks submit child work and return; idle workers can steal metadata batches instead of waiting on a directory-work channel. Directories with at least 256 entries distribute metadata work in batches of 64. Smaller directories avoid that extra scheduling overhead. The worker count remains controlled by `--threads`; a separate coordinator waits outside the worker pool and does not scan files.

Directory enumeration collects names without separately requesting each entry's file type. A single metadata read supplies type, owner, group, allocated/apparent sizes, and hard-link identity. Each full metadata object is immediately reduced to the fields needed downstream. Progress counters update once per metadata batch rather than once per file. Large name lists also sort through the worker pool.

Results pass through a bounded 32-message channel to the collector. Parallel completion order does not determine accounting: sorted depth-first tree construction afterward preserves deterministic node order and hard-link attribution, followed by the existing bottom-up ownership aggregation. The serial path avoids both a worker pool and a channel. Cancellation checks remain in enumeration, metadata work, scheduling, and tree construction.

The TUI and group/user filtering behavior are unchanged. All subdirectories remain available for interactive browsing, so pdu's shallow-tree retention technique is not used. Hard-link deduplication stays enabled, and the TUI keeps scan progress. HDD autodetection is not added; `--threads 1` remains available for rotational or sensitive shared storage.

The replacement also removes jwalk and its now-unused transitive dependencies. Rayon was already present transitively and is now a direct dependency.

## Measurements

macOS ARM64, 4 KiB per regular file, 30,000 files per layout, seven warm-cache repetitions in randomized command order. Each executable received a warmup. No system caches were flushed. End-to-end timings include process startup, scanning, ownership aggregation, and JSON serialization; measured stdout was discarded. This table uses eight workers for both zhandu versions.

| Layout | Before | After | Before / after | System du |
| --- | ---: | ---: | ---: | ---: |
| One folder, 30,000 files | 122.9 ms | 58.8 ms | 2.09× | 47.3 ms |
| 300 sibling folders × 100 files | 41.9 ms | 42.5 ms | 0.99× | 47.3 ms |
| 80 nested folders × 375 files | 218.1 ms | 85.8 ms | 2.54× | 43.1 ms |

The spread layout is essentially unchanged; treat its small timing difference as noise. The main benefit is eliminating the per-directory metadata bottleneck in flat and deep layouts. System du remains faster in the flat and deep fixtures, so this is not a claim that zhandu is the fastest overall disk scanner.

Peak RSS measured in a separate execution:

| Layout | Before, 8 workers | After, 8 workers |
| --- | ---: | ---: |
| One folder, 30,000 files | 26.9 MiB | 19.8 MiB |
| 300 sibling folders × 100 files | 19.1 MiB | 19.2 MiB |
| 80 nested folders × 375 files | 24.4 MiB | 19.8 MiB |

Memory is still proportional to the full tree and directory/owner combinations. This design collects compact scan records before constructing the navigable tree; it is not a constant-memory index. The spread fixture's single-worker peak RSS increased from about 14.5 to 18.6 MiB. Raw results include all one-, four-, and eight-worker measurements and binary SHA-256 hashes.

These fixtures use one owner/group. Multi-owner correctness is tested separately. Cold-cache, HDD, network-storage, very large tree, and Linux performance remain unmeasured. The performance figures should not be generalized to those environments.

## Correctness and validation

- Before/after JSON reports match in completeness, entry count, allocated/apparent/inode totals, directory self-usage, group/user partitions, and immediate children for every benchmark configuration.
- Allocated totals match system du for all three fixtures.
- 13 Rust tests pass. The added 1,024-file test exercises parallel metadata reads, nested directories, symlinks, hard links, deterministic serial/parallel node ordering and accounting, and exact completion progress counts.
- Existing tests continue to cover sparse files, real and synthetic group ownership, combined UID/GID filters, permission errors, exclusions, cancellation, deep trees, and TUI navigation.
- Four real-terminal smoke checks pass, including cancellation and terminal restoration. Formatting and Clippy with warnings denied pass.
- These performance measurements predate the native multi-platform release workflow; they are macOS-only, irrespective of later CI validation. A real cross-device mount fixture remains untested.

## Reproduce

The saved pre-change executable is `benchmark-results/zhandu-before-pdu`. The baseline binary and raw benchmark data are local, ignored build artifacts; copy them separately when transferring this project. The baseline is the build immediately before this optimization, rather than the earlier measurements recorded before renaming zdu.

```sh
cargo build --release --locked
python3 scripts/benchmark.py target/release/zhandu --baseline benchmark-results/zhandu-before-pdu --directories 1 --files-per-dir 30000 --output benchmark-results/pdu-flat.json
python3 scripts/benchmark.py target/release/zhandu --baseline benchmark-results/zhandu-before-pdu --output benchmark-results/pdu-spread.json
python3 scripts/benchmark.py target/release/zhandu --baseline benchmark-results/zhandu-before-pdu --directories 80 --files-per-dir 375 --deep --output benchmark-results/pdu-deep.json
```

Raw results: [flat](benchmark-results/pdu-flat.json), [spread](benchmark-results/pdu-spread.json), [deep](benchmark-results/pdu-deep.json).
