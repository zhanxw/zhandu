# zhandu

Fast disk-usage exploration in your terminal, with user/group filters, live scan results and cached previews. The optional **zhandu-vis** companion explores saved scans through eight browser visualizations.

## Install or upgrade

macOS / Linux (no Rust required):

```sh
curl -fsSL https://raw.githubusercontent.com/zhanxw/zhandu/main/install.sh | sh
```

Windows x64 (PowerShell):

```powershell
irm https://raw.githubusercontent.com/zhanxw/zhandu/main/install.ps1 | iex
```

Run the same command again to upgrade. [Platforms, custom install directories and Cargo installation](docs/terminal-guide.md#run).

## Your first scan

```sh
zhandu ~/Downloads
```

Use arrows to navigate, `Enter` to open a directory, `?` for help, and `q` to quit. Use `u` / `g` to explore ownership. Cached results appear immediately on subsequent visits while the scan refreshes.

For a background scan without a TUI:

```sh
zhandu ~/Downloads --scan-only
```

## Optional browser companion: zhandu-vis

Install or upgrade **both executables** on macOS / Linux:

```sh
curl -fsSL https://raw.githubusercontent.com/zhanxw/zhandu/main/zhandu-vis/install.sh | sh -s -- --with-scanner
```

Then open a directory:

```sh
zhandu-vis ~/Downloads
```

The viewer creates a first saved scan when needed. Existing results open immediately; scans older than one hour refresh automatically. [Windows installation and viewer quick start](zhandu-vis/README.md).

## Watch and learn

- [14-second overview](docs/demo/zhandu-intro.mp4)
- [Slower walkthrough with captions](docs/demo/zhandu-walkthrough.mp4) · [transcript](docs/demo/walkthrough.md)
- [Terminal guide](docs/terminal-guide.md): keys, deletion confirmation, filters, cache locations, accounting and performance.
- [Viewer guide](zhandu-vis/GUIDE.md): lenses, partial results, refresh controls, remote access and large datasets.
- [Demo production notes](docs/demo/README.md)

MIT licensed. [Source and releases](https://github.com/zhanxw/zhandu).
