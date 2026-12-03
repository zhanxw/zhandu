#!/usr/bin/env python3
"""Compare identical live-consumer Rust harnesses on a warm generated fixture.

Build src/scan_benchmark.rs into each revision's release lib-test executable.
This isolates streaming/application cost; it excludes TUI painting and SQLite I/O.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import platform
import random
import statistics
import subprocess
import tempfile

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("after", type=Path)
parser.add_argument("before", type=Path)
parser.add_argument("--directories", type=int, default=100)
parser.add_argument("--files-per-dir", type=int, default=300)
parser.add_argument("--deep", action="store_true")
parser.add_argument("--repeats", type=int, default=7)
parser.add_argument("--output", type=Path, required=True)
args = parser.parse_args()
assert min(args.directories, args.files_per_dir, args.repeats) > 0
binaries = {"before": args.before.resolve(), "after": args.after.resolve()}
runs = {f"{version}-{mode}": [] for version in binaries for mode in ("fresh", "cached")}
with tempfile.TemporaryDirectory(prefix="zhandu-live-bench-") as tmp:
    root = Path(tmp)
    parent = root
    for d in range(args.directories):
        directory = parent / f"d{d:03}"
        directory.mkdir()
        for f in range(args.files_per_dir):
            (directory / f"f{f:05}").write_bytes(bytes(4096))
        if args.deep:
            parent = directory

    def run(label):
        version, mode = label.split("-")
        env = {**os.environ, "ZHANDU_BENCH_PATH": tmp, "ZHANDU_BENCH_THREADS": "8"}
        env.pop("ZHANDU_BENCH_CACHED", None)
        if mode == "cached":
            env["ZHANDU_BENCH_CACHED"] = "1"
        output = subprocess.check_output([str(binaries[version]), "scan_benchmark::live_scan_performance", "--ignored", "--nocapture"], env=env, text=True)
        return json.loads(next(line[6:] for line in output.splitlines() if line.startswith("BENCH ")))

    reference = None
    for label in runs:
        result = run(label)
        if reference is None:
            reference = result["total"]
        assert result["total"] == reference
    rng = random.Random(42)
    for _ in range(args.repeats):
        order = list(runs)
        rng.shuffle(order)
        for label in order:
            result = run(label)
            assert result["total"] == reference
            runs[label].append(result)
report = {
    "platform": platform.platform(), "architecture": platform.machine(),
    "binary_sha256": {label: hashlib.sha256(path.read_bytes()).hexdigest() for label, path in binaries.items()},
    "scope": "warm live scanner + live consumer + final tree, 8 workers; no TUI painting or SQLite; cached includes preview indexing but excludes initial scan",
    "fixture": {"directories": args.directories, "files_per_dir": args.files_per_dir, "deep": args.deep},
    "runs": {label: {"median_seconds": statistics.median(x["seconds"] for x in samples), "median_first_entry_seconds": statistics.median(x["first_entry_seconds"] for x in samples), "samples": samples} for label, samples in runs.items()},
}
args.output.parent.mkdir(parents=True, exist_ok=True)
args.output.write_text(json.dumps(report, indent=2) + "\n")
for label, result in report["runs"].items():
    print(f"{label}: {result['median_seconds'] * 1000:.1f} ms; first update {result['median_first_entry_seconds'] * 1000:.1f} ms")
