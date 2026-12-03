**zhandu-vis 0.1.2** makes Age–size scatter useful before timestamps finish loading.

- Every selected cached file size appears immediately in a separate **Age pending / unavailable** area. The size axis uses cached sizes from the start, rather than a misleading default byte scale.
- Timestamp lookups publish independently, with UI updates roughly every 250 ms. A slow lookup no longer holds back an entire batch of 16 files.
- Ready points move onto the age axis. Pending and unavailable ages stay visible at their cached sizes, with explicit counts.
- Successful timestamps are reused for up to 60 seconds in a bounded 2,048-entry session cache. **Refresh timestamps** bypasses it; unavailable results are retried on subsequent requests.
- Filesystem concurrency stays bounded to two calls across replaced requests. The duplicate final-file metadata lookup was removed, retaining ancestor symlink checks and Unix identity validation.
- Regression tests cover immediate marks and correct size axes, progressive results alongside a deliberately slow file, unavailable counts, cache reuse, explicit refresh, lens switching, and Ctrl+C. Test delays exist only in debug builds.
- zhandu’s scanner and source cache remain unchanged. All eight lenses and progressive million-file previews are retained.

## Install or upgrade

macOS / Linux:

```sh
curl -fsSL https://raw.githubusercontent.com/zhanxw/zhandu/main/zhandu-vis/install.sh | sh
```

Windows x64 (PowerShell):

```powershell
irm https://raw.githubusercontent.com/zhanxw/zhandu/main/zhandu-vis/install.ps1 | iex
```

Restart the viewer after upgrading and open its newly printed URL. With Rust installed: `cargo install zhandu-vis --locked`.

Binaries: Linux x64 (glibc 2.35+) / ARM64 (glibc 2.39+), macOS Intel / Apple Silicon, and Windows x64. Downloads include SHA-256 checksums. The terminal program keeps its separate latest release.
