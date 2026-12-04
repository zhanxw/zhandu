# Disk atlas walkthrough

[Watch the captioned walkthrough](zhandu-walkthrough.mp4). The recording runs at normal speed with nine seconds per explanation. There is no audio; the on-screen captions are reproduced below. It uses disposable synthetic files with deliberately varied sizes and modification dates, not personal files, and is not a speed benchmark.

1. Install both programs with the combined installer, then run `zhandu-vis ~/Downloads`. The opening command card is illustrative; the recording scans a real synthetic Example-project directory using an explicit temporary database and scanner path.
2. A missing cache is created in the background. The page opens its saved results automatically. A large first scan can take longer; this demonstration uses a small fixture.
3. Last scan shows freshness. Auto refresh defaults to one hour. Scan now updates disk usage.
4. Expand Scan details and errors for scan status, the next scheduled scan, or Reload saved snapshot.
5. Fossils & Dust plots file size against age. During import, previews cover only files processed so far. The completed small fixture in this video does not demonstrate million-file import latency.
6. Refresh timestamps rereads displayed files’ ages. It does not rescan disk usage. Hover a point for its full path.
7. Pause scheduling prevents future automatic scans. An already-running scan continues; Scan now still works.
8. Pause graph updates freezes only the display. Background work continues. Resume to see the newest results.

Reproduce with `node zhandu-vis/web/record-walkthrough.mjs` after building both executables in debug mode and installing Playwright Chromium and FFmpeg. Optional `VIS_BINARY`, `SCAN_BINARY`, and `VIS_BROWSER` select local executables.
