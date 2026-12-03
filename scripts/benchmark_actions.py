#!/usr/bin/env python3
"""Build two pinned checkouts and run paired native speed/memory benchmarks.

Temporary source instrumentation is identical for both builds; product sources
in the workflow checkout are not edited. No third-party Python packages needed.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import platform
import random
import shutil
import statistics
import subprocess
import tempfile
import time

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent


def command(args, **kwargs):
    return subprocess.check_output([str(a) for a in args], text=True, **kwargs).strip()


def build(checkout, destination):
    revision = command(["git", "rev-parse", "HEAD"], cwd=checkout)
    harness = (ROOT / "src/scan_benchmark.rs").read_text()
    # The identical harness must work with the baseline that predates it.
    lib = checkout / "src/lib.rs"
    source = lib.read_text()
    if "mod scan_benchmark;" not in source:
        source += "\n#[cfg(test)]\nmod scan_benchmark;\n"
    if os.name == "nt":
        memory = (HERE / "bench/windows_memory.rs").read_text()
        (checkout / "src/bench_memory.rs").write_text(memory)
        source += "\n#[cfg(test)]\nmod bench_memory;\n"
        main = checkout / "src/main.rs"
        main_source = main.read_text()
        assert main_source.count("    std::process::exit(code);") == 1
        main.write_text("mod bench_memory;\n" + main_source.replace(
            "    std::process::exit(code);", "    bench_memory::record();\n    std::process::exit(code);"))
        harness = harness.replace('    println!(', '    crate::bench_memory::record();\n    println!(')
    lib.write_text(source)
    (checkout / "src/scan_benchmark.rs").write_text(harness)
    destination.mkdir(parents=True, exist_ok=True)
    # Keep exact benchmark-only edits alongside results for auditing.
    (destination / "instrumentation.patch").write_text(command(["git", "diff"], cwd=checkout))
    subprocess.run(["cargo", "build", "--release", "--locked"], cwd=checkout, check=True)
    suffix = ".exe" if os.name == "nt" else ""
    cli = destination / ("zhandu" + suffix)
    shutil.copy2(checkout / "target/release" / ("zhandu" + suffix), cli)
    output = command(["cargo", "test", "--release", "--locked", "--lib", "--no-run", "--message-format=json"], cwd=checkout)
    executables = [x["executable"] for line in output.splitlines() if (x := json.loads(line)).get("executable") and x.get("profile", {}).get("test")]
    assert len(executables) == 1
    live = destination / ("live" + suffix)
    shutil.copy2(executables[0], live)
    return {"revision": revision, "cli": cli, "live": live,
            "sha256": {"cli": hashlib.sha256(cli.read_bytes()).hexdigest(), "live": hashlib.sha256(live.read_bytes()).hexdigest()}}


def invoke(args, env, memory=False):
    with tempfile.TemporaryFile() as output, tempfile.TemporaryDirectory(prefix="zdu-memory-") as tmp:
        memory_file = Path(tmp) / "peak.txt"
        env = dict(env)
        env.pop("ZHANDU_BENCH_MEMORY", None)
        if memory and os.name == "nt":
            env["ZHANDU_BENCH_MEMORY"] = str(memory_file)
        start = time.perf_counter()
        invocation = [str(a) for a in args]
        if memory and platform.system() == "Linux":
            # A forked Python launcher can set a floor on wait4's lifetime peak.
            # GNU time forks from a small native process before exec'ing zhandu.
            invocation = ["/usr/bin/time", "-f", "%M", "-o", str(memory_file), *invocation]
        child = subprocess.Popen(invocation, stdout=output, env=env)
        if memory and platform.system() == "Linux":
            child.wait()
            peak = int(memory_file.read_text()) * 1024
        elif memory and os.name != "nt":
            _, status, usage = os.wait4(child.pid, 0)
            child.returncode = os.waitstatus_to_exitcode(status)
            peak = usage.ru_maxrss * (1 if platform.system() == "Darwin" else 1024)
        else:
            child.wait()
            peak = int(memory_file.read_text()) if memory else None
        elapsed = time.perf_counter() - start
        assert child.returncode == 0, (args, child.returncode)
        output.seek(0)
        text = output.read().decode("utf-8")
        return text, elapsed, peak


def accounting(text):
    report = json.loads(text)
    assert report["complete"] and report["error_count"] == 0
    # Windows intern IDs are process-local. Compare stable SIDs instead.
    def normalize(value):
        if isinstance(value, dict):
            return {k: normalize(v) for k, v in value.items() if not (k == "id" and value.get("sid"))}
        if isinstance(value, list):
            return sorted((normalize(v) for v in value), key=lambda x: json.dumps(x, sort_keys=True))
        return value
    return normalize({k: report[k] for k in ("entries", "total", "directory_self", "groups", "users", "children", "error_count", "complete")})


def benchmark(binaries, layout, repeats, files):
    with tempfile.TemporaryDirectory(prefix="zdu-bench-") as tmp:
        root = Path(tmp)
        if layout == "wide":
            directories, per_dir = 1, files
        elif layout == "siblings":
            directories, per_dir = 300, files // 300
        else:
            directories, per_dir = 60, files // 60
        assert directories * per_dir == files
        parent = root
        for d in range(directories):
            directory = parent / ("d" if layout == "nested" else f"d{d:03}")
            directory.mkdir()
            for f in range(per_dir):
                (directory / f"f{f:05}").write_bytes(bytes(4096))
            if layout == "nested":
                parent = directory
        # Record the actual filesystem of the fixture rather than assuming runner storage.
        if os.name == "nt":
            filesystem = command(["powershell", "-NoProfile", "-Command", f"Get-Volume -DriveLetter '{root.drive[0]}' | Select-Object FileSystemType,AllocationUnitSize | ConvertTo-Json -Compress"])
        elif platform.system() == "Linux":
            filesystem = command(["findmnt", "-T", root, "-no", "FSTYPE,SOURCE,OPTIONS"])
        else:
            filesystem = platform.system()
        commands = {}
        for version, binary in binaries.items():
            for workers in (1, 4, 8):
                commands[f"{version}/cli/{workers}"] = ([binary["cli"], "--json", "--numeric-ids", "--threads", str(workers), root], {})
            for mode in ("fresh", "cached"):
                env = {"ZHANDU_BENCH_PATH": tmp, "ZHANDU_BENCH_THREADS": "8"}
                if mode == "cached":
                    env["ZHANDU_BENCH_CACHED"] = "1"
                commands[f"{version}/live-{mode}/8"] = ([binary["live"], "scan_benchmark::live_scan_performance", "--ignored", "--nocapture"], env)
        runs = {key: {"seconds": [], "peak_bytes": [], "first_entry_seconds": []} for key in commands}
        reference = None
        def run(key, memory=False):
            nonlocal reference
            args, extra = commands[key]
            env = dict(os.environ)
            env.pop("ZHANDU_BENCH_CACHED", None)
            env.update(extra)
            text, elapsed, peak = invoke(args, env, memory)
            first = None
            if "/cli/" in key:
                current = accounting(text)
                if reference is None:
                    reference = current
                assert current == reference, f"{layout}: accounting mismatch for {key}"
            else:
                current = json.loads(next(line[6:] for line in text.splitlines() if line.startswith("BENCH ")))
                assert current["total"] == reference["total"]
                elapsed = current["seconds"]
                first = current["first_entry_seconds"]
                runs[key]["node_bytes"] = current["node_bytes"]
            if memory:
                assert peak > 0
                runs[key]["peak_bytes"].append(peak)
            return elapsed, first
        for key in commands:
            run(key)  # explicit warmup, accounting validation
        rng = random.Random(42)
        for _ in range(repeats):
            order = list(commands)
            rng.shuffle(order)
            for key in order:
                seconds, first = run(key)
                runs[key]["seconds"].append(seconds)
                if first is not None:
                    runs[key]["first_entry_seconds"].append(first)
        for _ in range(3):
            order = list(commands)
            rng.shuffle(order)
            for key in order:
                run(key, memory=True)
        for values in runs.values():
            values["median_seconds"] = statistics.median(values["seconds"])
            values["median_peak_bytes"] = statistics.median(values["peak_bytes"])
        return {"layout": layout, "directories": directories, "files": files, "bytes_per_file": 4096,
                "filesystem": filesystem, "total": reference["total"], "runs": runs}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("before", type=Path)
    parser.add_argument("after", type=Path)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--files", type=int, default=30000)
    parser.add_argument("--repeats", type=int, default=7)
    args = parser.parse_args()
    assert args.repeats > 0 and args.files > 0 and args.files % 300 == 0
    args.output.mkdir(parents=True, exist_ok=True)
    shutil.copy2(ROOT / "src/scan_benchmark.rs", args.output / "scan_benchmark.rs")
    shutil.copy2(HERE / "bench/windows_memory.rs", args.output / "windows_memory.rs")
    hardware = (command(["powershell", "-NoProfile", "-Command", "Get-CimInstance Win32_Processor | Select-Object Name,NumberOfCores,NumberOfLogicalProcessors | ConvertTo-Json -Compress"])
                if os.name == "nt" else command(["lscpu", "-J"]) if platform.system() == "Linux" else platform.processor())
    with tempfile.TemporaryDirectory(prefix="zdu-binaries-") as tmp:
        binaries = {version: build(checkout.resolve(), Path(tmp) / version) for version, checkout in [("before", args.before), ("after", args.after)]}
        for version in binaries:
            shutil.copy2(Path(tmp) / version / "instrumentation.patch", args.output / f"{version}-instrumentation.patch")
        report = {"platform": platform.platform(), "architecture": platform.machine(), "cpu_count": os.cpu_count(),
                  "processor": platform.processor(), "hardware": hardware, "benchmark_revision": os.getenv("GITHUB_SHA"), "rustc": command(["rustc", "-Vv"]),
                  "run_url": f"https://github.com/{os.getenv('GITHUB_REPOSITORY')}/actions/runs/{os.getenv('GITHUB_RUN_ID')}",
                  "revisions": {v: {k: b[k] for k in ("revision", "sha256")} for v,b in binaries.items()},
                  "method": "warm filesystem cache; randomized seven-run timing order (or --repeats); three separate peak-memory runs; explicit 1/4/8 workers; no automatic-worker comparison",
                  "memory_metric": "kernel PeakWorkingSetSize queried inside process before exit" if os.name == "nt" else "GNU time %M (child peak RSS), converted from KiB to bytes",
                  "live_scope": "scanner + consumer + final tree; cached includes indexing, excludes SQLite and terminal rendering; lifetime memory also includes initial reference scan",
                  "layouts": []}
        for layout in ("wide", "siblings", "nested"):
            print(f"Benchmarking {layout}...", flush=True)
            report["layouts"].append(benchmark(binaries, layout, args.repeats, args.files))
            (args.output / "results.json").write_text(json.dumps(report, indent=2) + "\n")
        lines = [f"## {platform.system()} {platform.machine()}", "", "Median of warm-cache paired runs. Memory is median peak from three separate executions.", "", "| Layout / mode | Before ms | After ms | Speedup | Before MiB | After MiB |", "|---|---:|---:|---:|---:|---:|"]
        for layout in report["layouts"]:
            for mode in ("cli/1", "cli/4", "cli/8", "live-fresh/8", "live-cached/8"):
                b,a = (layout["runs"][f"{v}/{mode}"] for v in ("before", "after"))
                lines.append(f"| {layout['layout']} {mode} | {b['median_seconds']*1000:.1f} | {a['median_seconds']*1000:.1f} | {b['median_seconds']/a['median_seconds']:.2f}× | {b['median_peak_bytes']/2**20:.2f} | {a['median_peak_bytes']/2**20:.2f} |")
        summary = "\n".join(lines) + "\n"
        (args.output / "summary.md").write_text(summary, encoding="utf-8")
        print(summary)
        if os.getenv("GITHUB_STEP_SUMMARY"):
            with open(os.environ["GITHUB_STEP_SUMMARY"], "a", encoding="utf-8") as f:
                f.write(summary)


if __name__ == "__main__":
    main()
