# Journal-assisted refresh, December 3, 2026

## Results

macOS ARM64, local APFS, release build, eight workers, seven paired repetitions per scenario, alternating order. These are **end-to-end background refresh** timings: SQLite load, cached preview indexing, live delta processing, journal query (when enabled), scanning/reconciliation and SQLite save. Terminal drawing and process startup are excluded. Each result is checked entry-by-entry against a fresh full scan, including identity, parent/name, ownership, allocated/apparent/inode totals and hard-link attribution.

The comparison uses the same candidate code with journal enabled or disabled. Disabled follows the v0.7.0 full-refresh algorithm, rather than a separately compiled old binary. This isolates the refresh strategy and keeps cache schema/toolchain identical. Timings are warm-filesystem medians; no system caches were flushed. Background filesystem activity affects FSEvents replay and timing.

| Files | Scenario | Full refresh | Journal refresh | Speedup |
| ---: | --- | ---: | ---: | ---: |
| 30,000 | unchanged | 152.5 ms | 132.4 ms | 1.15× |
| 30,000 | one directory changed | 166.9 ms | 134.1 ms | 1.24× |
| 30,000 | hard-link fallback | 151.6 ms | 159.7 ms | 0.95× |
| 300,000 | unchanged | 1235.3 ms | 828.3 ms | 1.49× |
| 300,000 | one directory changed | 1218.8 ms | 790.6 ms | 1.54× |
| 300,000 | hard-link fallback | 1179.2 ms | 1196.0 ms | 0.99× |

The smaller fixture contains 100 directories × 300 regular 140-byte files; the larger contains 100 × 3,000 sparse files with a logical length of 4 KiB. Both are metadata workloads. The sparse fixture avoids filling local storage; do not infer throughput differences between fixture sizes from these numbers. The changed-file scenario modifies one file in one directory. Its other 99 directories reuse **99% of cached file entries**. Historic event overlap also caused one directory to be rechecked in the nominally unchanged scenario. The no-change fast path can avoid node-table rewriting entirely when replay and directory checks find no changes.

Hard-link scenarios create an alias outside the scan root. All results use full scanning and preserve correct attribution; the table includes the cost of deciding to fall back. Recent removed hard links can continue to force fallback while overlapping history is replayed. During an earlier repeated run, that overlap made a 30,000-file ordinary-change case about 43% slower than full refresh. This is a real limitation, not a guarantee that every refresh improves. `--no-journal` keeps the preview and bypasses that overhead. The replay wait is bounded at two seconds; unsupported platforms bypass it entirely.

Raw final samples: [30,000 files](30000.json), [300,000 files](300000.json), [environment and executable hash](environment.json). An initial timing run concurrent with fixture generation hitting disk capacity was discarded; the incomplete fixture was removed before these runs. Memory reduction, cold-cache speed, network storage and Linux/Windows journal acceleration are **not** claimed by this benchmark. Reuse retains an additional cached tree while validating it, so memory can increase.

## Safety and scope

- The initial backend supports only the local macOS system APFS Data volume. Linux, Windows, external volumes and unrecognized paths use the existing full scan. The first launch with an old snapshot also performs a full scan.
- A checkpoint binds the scan to its root inode/device, volume journal UUID, boot session, credentials and mount table. The cursor is captured **before** work begins. Events during the scan remain eligible for the next replay.
- FSEvents uses `FullHistory`, `FileEvents`, extended file IDs and synchronous flush. All overlapping history is processed, including IDs older than the requested cursor. An empty response alone never authorizes reuse: history completion and successful flush are required.
- The entire device is watched so an alias outside the root cannot hide changes to a cached inode. Hard-link flags involving cached inodes, outside-path events involving cached inodes, missing identities, dropped/wrapped history, root/mount events, unknown flags and malformed paths reject reuse. Full scans containing hard links do not produce eligible checkpoints, even if only one of their links is inside the root.
- Every cached directory is checked for identity, UID/GID, mode, timestamps and current enumeration/access permission. Identity/permission failures force a full scan; changed timestamps dirty the subtree. File events rescan their containing directory recursively. Directory timestamps never substitute for journal history when validating file content/ownership.
- Changed subtrees go through the normal deterministic scanner and owner aggregation. Discovering a hard link or failing validation during an incremental pass discards that result and runs a full scan. Partial results and cancelled work never authorize reuse.
- SQLite schema 3 stores checkpoints and nodes in one transaction. Unchanged refreshes use a generation-checked update of the checkpoint/freshness, preserving newer concurrent writes. Version-1/2 snapshots migrate as previews without invented journal history. Deletion still revalidates filesystem metadata independently.
- Native replay runs on a separate worker with a bounded caller wait; only one replay can remain pending in a process. A stalled daemon cannot create an unbounded number of workers.

FSEvents is not an atomic filesystem snapshot. Changes made concurrently with a refresh may appear on the next refresh, as with ordinary scans. Reboot/identity checks deliberately limit cross-session trust. There is no continuous background watcher after refresh completes.

API references: Apple's [FSEvents programming guide](https://developer.apple.com/library/archive/documentation/Darwin/Conceptual/FSEvents_ProgGuide/UsingtheFSEventsFramework/UsingtheFSEventsFramework.html) and the local Apple SDK `FSEvents.h` contracts for `kFSEventStreamCreateFlagFullHistory`, `FSEventStreamFlushSync`, `FSEventsCopyUUIDForDevice` and extended file IDs. The dfdu investigation motivated the approach, but its marker/settle-delay replay strategy was not used as a freshness guarantee.

## Validation and reproduction

Unit coverage includes selective subtree reconstruction versus full accounting, incomplete/malformed directory proofs, credential/identity mismatch, permission failures, cancellation, transactional checkpoint updates, stale writers, cache migration and corrupt journal data. Native ignored tests repeatedly modify files immediately before replay and compare end-to-end refresh results after writes, renames and external hard links. CI runs those tests on both macOS architectures; normal full-scan tests remain enabled on Linux and Windows.

```sh
cargo test --locked
cargo test --locked native_replay -- --ignored --test-threads=1
cargo test --locked journal_refresh_native_correctness -- --ignored --test-threads=1
python3 scripts/benchmark_journal.py --output /tmp/zhandu-journal-results
```

Run native journal tests outside a restrictive sandbox. The benchmark creates throwaway fixtures, modifies their designated file and tests an external hard link. Its built-in harness also accepts `ZHANDU_BENCH_PATH`, but **use only a dedicated benchmark fixture**: it replaces `d000/f00000`. Reported final runs used the existing generated fixtures after filesystem-cache warmup. A newly generated fixture may replay creation events and trigger more rescanning; preserve all samples and reuse counts when comparing runs.
