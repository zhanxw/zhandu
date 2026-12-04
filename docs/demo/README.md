# Introductory demos

- **zhandu-intro.mp4 / zhandu-intro.gif**: 14-second overview of terminal browsing and the optional zhandu-vis companion, including all eight lenses, a user filter, and directory navigation. The README uses the GIF as a linked preview.
- **zhandu-refresh.mp4 / zhandu-refresh.gif**: new 14-second headless-scan and automatic-refresh introduction, including full-path tooltips and pause/resume scheduling.
- **zhandu-demo.mp4 / zhandu-demo.gif**: original 13-second terminal walkthrough, retained as a historical TUI recording; newer refresh controls are shown in the current introductions.

The introduction uses real UI recordings with synthetic sample data. The terminal excerpt uses sample sparse files in apparent-size mode. Browser sizes are illustrative values in a synthetic cache, and live timestamps come from generated temporary files. Neither recording exposes a user's actual scan database.

## Rebuild the introduction

From the repository root, with Rust, Node.js, Python 3, FFmpeg (including libx264), and Playwright Chromium installed:

```sh
cargo build --locked --release --manifest-path zhandu-vis/Cargo.toml
npm ci --prefix zhandu-vis/web
cd zhandu-vis/web
npx playwright install chromium
cd ../..
node zhandu-vis/web/record-demo.mjs /tmp/zhandu-vis-demo
node zhandu-vis/web/compose-demo.mjs /tmp/zhandu-vis-demo
```

Set `VIS_BROWSER` to use an existing Chromium executable, `VIS_BINARY` to use another viewer build, or `PYTHON` to choose Python. On Windows, use an appropriate temporary directory in place of `/tmp/zhandu-vis-demo` and ensure `ffmpeg` is on PATH.

The recording script creates and removes its own sample tree and database, starts the viewer on loopback, records actual interactions, and writes a WebM plus timing metadata. The composition script takes 2.5 seconds from the terminal demo and fits the browser segment into 11.5 seconds, adds caption bars, and produces:

- MP4: 1280 × 800, H.264, 25 fps, 14 seconds, fast-start metadata, no audio.
- GIF preview: 960 × 600, 10 fps, 128-color palette, looping.

Playback speed of the browser segment is adjusted to fit the 14-second overview; use the viewer guide for controls and explanations. Browser wait times are not performance measurements.

## Automatic refresh introduction

Build/install zhandu 0.8.0+ as well as the current viewer. Then run:

```sh
SCAN_BINARY=/path/to/zhandu node zhandu-vis/web/record-refresh.mjs /tmp/zhandu-refresh-demo
```

The script makes real synthetic files, runs `zhandu --scan-only`, and captures its actual
status output. For staging, it changes only the sample cache's saved timestamp to two
hours ago and adds a new file. The viewer's default scheduler performs the subsequent
real rescan. The recording shows refreshed data, a full-path tooltip, and automatic-refresh
pause/resume. No scanner delay or fake graph result is injected. Total playback is condensed
to 14 seconds; this is an introduction, not a speed benchmark. Output is H.264 MP4 plus a
looping GIF; neither has audio. Both READMEs link the recordings.

## Slower first-run walkthrough

[Captioned walkthrough](zhandu-walkthrough.mp4) · [Transcript and reproduction](walkthrough.md). Normal playback speed, with nine seconds per explanation. The existing 14-second overview remains available.
