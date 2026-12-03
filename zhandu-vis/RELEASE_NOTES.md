**zhandu-vis 0.1.1** adds progressive previews and fixes lens switching during slow timestamp reads.

- Largest-512 previews appear while the saved cache imports; pause/resume updates or switch to all-entry totals.
- Shared result locks are released before filesystem reads, keeping HTTP requests responsive even when metadata is slow.
- Timestamp enrichment runs separately from cached-size queries. Switching away from Age–size scatter supersedes its request, so late timestamp results cannot replace the selected lens.
- Both work queues retain only the latest pending request instead of rejecting new input with “Viewer busy.” Filesystem concurrency remains bounded to two workers; a blocked filesystem call does not block ordinary views.
- Regression tests switch scatter → Sankey/icicle while metadata calls are deliberately delayed, submit a burst of requests, and verify stale results are ignored. Delay injection exists only in debug builds, not release binaries.
- Ctrl+C interrupts active SQLite work and cancels pending requests. Shutdown waits at most 250 ms for the data worker rather than hanging behind long operations. If an OS call cannot finish, private temporary files may remain.
- Million-file preview and browser interaction tests pass. The source cache is read-only and zhandu’s scanner remains unchanged.

## Install or upgrade

macOS / Linux:

```sh
curl -fsSL https://raw.githubusercontent.com/zhanxw/zhandu/main/zhandu-vis/install.sh | sh
```

Windows x64 (PowerShell):

```powershell
irm https://raw.githubusercontent.com/zhanxw/zhandu/main/zhandu-vis/install.ps1 | iex
```

Stop the old viewer before upgrading, then run `zhandu-vis` and open its newly printed URL. Downloads are checksum-verified. With Rust installed: `cargo install zhandu-vis --locked`.

Binaries: Linux x64 (glibc 2.35+) / ARM64 (glibc 2.39+), macOS Intel / Apple Silicon, and Windows x64. The companion release preserves the terminal program’s separate latest-release installer.
