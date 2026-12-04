# zhandu-vis

Explore disk usage in eight browser views, from directory maps to file age and size. Works from zhandu’s saved scan database, with progressive previews of the largest 512 files.

## Install or upgrade

Install **both the scanner and viewer** on macOS / Linux:

```sh
curl -fsSL https://raw.githubusercontent.com/zhanxw/zhandu/main/zhandu-vis/install.sh | sh -s -- --with-scanner
```

Windows x64 (PowerShell):

```powershell
$env:ZHANDU_VIS_WITH_SCANNER='1'; irm https://raw.githubusercontent.com/zhanxw/zhandu/main/zhandu-vis/install.ps1 | iex
```

Repeat to upgrade both. Omit `--with-scanner` (or unset `ZHANDU_VIS_WITH_SCANNER`) to install only the viewer. Both executables go into the viewer install directory. Downloads are checksum-verified; each executable is replaced separately. [Custom directories, pinned versions, platform requirements and Cargo](GUIDE.md#install-and-run).

## Open your first directory

```sh
zhandu-vis ~/Downloads
```

A browser opens. If that directory has no saved scan, zhandu runs in the background and the page fills when results are saved. Requires zhandu 0.8.0+ beside the viewer or on PATH; use `--scanner /path/to/zhandu` to choose it explicitly. PATH limits the saved-scan menu to that directory.

Already have cached scans? Run `zhandu-vis` to choose among them. With no cache, the page explains how to get started. `--no-auto-rescan` prevents automatic scans, including the first scan; `--database FILE` chooses a shared cache for both programs.

## Keep results fresh

| Control | What it does |
| --- | --- |
| Last scan / Auto refresh | Shows freshness and the scheduling interval (one hour by default) |
| Scan now | Scans the selected saved root using its original filters |
| Pause scheduling | Prevents new automatic scans; a running scan continues |
| Scan details and errors | Shows progress, errors, next due time and Reload saved snapshot |
| Pause graph updates | Freezes the graph while background work continues |
| Refresh timestamps | In Fossils & Dust only; rereads file ages, not disk usage |

Use `--rescan-after 6h` to change the interval. `--no-auto-rescan --allow-rescan` keeps manual scans available without scheduling. A first scan has no saved root yet: start it with PATH and automatic scans enabled.

## Learn more

- [14-second overview](../docs/demo/zhandu-intro.mp4)
- [Slower walkthrough](../docs/demo/zhandu-walkthrough.mp4) · [transcript](../docs/demo/walkthrough.md)
- [Full viewer guide](GUIDE.md): eight lenses, filters, partial previews, timestamps, security and remote access.
- [Performance](BENCHMARK.md) · [Release notes](RELEASE_NOTES.md)

By default the server listens only on localhost and requires a per-launch token. `--host 0.0.0.0` is opt-in; see the [remote access guide](GUIDE.md#remote-access-and-bind-addresses).
