The first release of **zhandu-vis**, an independent, read-only browser companion for zhandu scan caches.

- Eight lenses: cushioned treemap, sunburst, icicle, circle packing, weighted Voronoi treemap, Sankey, age–size scatter, and Hilbert map.
- Directory navigation, saved-root selection, user/group ID or SID filters, and allocated/apparent sizes.
- Bounded chart data and grouping of small entries; tested against synthetic million-file caches. Exact cached totals retain grouped bytes.
- Private disk-backed index; the viewer never modifies the source database or runs inside the zhandu scanner. Optional live timestamps use two viewer-owned workers for at most 512 files.
- Localhost by default, optional `--host 0.0.0.0`, IPv6 support, per-launch token authentication, and same-origin checks. Network access uses plain HTTP; use a trusted network or SSH tunnel.
- Embedded offline frontend: Node.js is not required to build or run the published crate.

## Install or upgrade

```sh
cargo install zhandu-vis --locked
zhandu-vis
```

Without Cargo, download the archive for your OS and architecture, verify its SHA-256 against `SHA256SUMS`, extract it, and run `zhandu-vis` (`zhandu-vis.exe` on Windows). Finish a scan in zhandu first, or use `--database PATH` to select an existing schema-v2/v3 cache from the same operating system.

Binaries: Linux x64 (glibc 2.35+) / ARM64 (glibc 2.39+), macOS Intel / Apple Silicon, and Windows x64. No notarization or Authenticode signing is provided.

```sh
zhandu-vis --database /path/to/scans.sqlite3
zhandu-vis --host 0.0.0.0 --port 6174 --no-open
```

For remote access, substitute the server address in the printed URL and retain the `#TOKEN` fragment. The existing zhandu installation scripts continue to install the terminal program only. This companion release is deliberately not the repository's "latest" release, preserving those installers.
