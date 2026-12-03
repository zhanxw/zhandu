#!/usr/bin/env python3
"""Run the macOS end-to-end journal/full-refresh comparison on throwaway fixtures.

Includes cache loading, cached live preview updates and saving, but not terminal
rendering. Seven alternating-order pairs per scenario; verifies every tree entry
against a fresh full scan. Native FSEvents access is required (outside a sandbox).
"""
import argparse
import json
from pathlib import Path
import shutil
import subprocess
import tempfile
import os


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--files", type=int, nargs="+", default=[30000, 300000])
    args = parser.parse_args()
    if any(n < 100 or n % 100 for n in args.files):
        parser.error("file counts must be positive multiples of 100")
    build = subprocess.run(
        ["cargo", "test", "--locked", "--release", "--lib", "--no-run", "--message-format=json"],
        check=True, text=True, stdout=subprocess.PIPE,
    )
    artifacts = [json.loads(line) for line in build.stdout.splitlines() if line.startswith("{")]
    binary = next(a["executable"] for a in artifacts if a.get("executable") and a.get("profile", {}).get("test"))
    args.output.mkdir(parents=True, exist_ok=True)
    for count in args.files:
        with tempfile.TemporaryDirectory(prefix="zhandu-journal-bench-") as tmp:
            root = Path(tmp)
            for d in range(100):
                if shutil.disk_usage(root).free < 700 * 1024**2:
                    raise RuntimeError("fixture generation stopped to preserve 700 MiB free space")
                directory = root / f"d{d:03}"
                directory.mkdir()
                for f in range(count // 100):
                    with (directory / f"f{f:05}").open("wb") as out:
                        if count <= 30000:
                            out.write(b"benchmark data" * 10)
                        else:
                            out.truncate(4096)  # sparse: benchmark metadata, save local disk space
            result = subprocess.run(
                [binary, "journal_refresh_benchmark", "--ignored", "--nocapture", "--test-threads=1"],
                env={**os.environ, "ZHANDU_BENCH_PATH": str(root)},
                text=True, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
            )
            (args.output / f"{count}.log").write_text(result.stdout)
            result.check_returncode()
            rows = [json.loads(line.split("JOURNAL_BENCH ", 1)[1])
                    for line in result.stdout.splitlines() if "JOURNAL_BENCH " in line]
            (args.output / f"{count}.json").write_text(json.dumps(rows, indent=2) + "\n")
            print(f"{count}: {len(rows)} samples saved to {args.output}", flush=True)


if __name__ == "__main__":
    main()
