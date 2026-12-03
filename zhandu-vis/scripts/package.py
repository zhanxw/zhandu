#!/usr/bin/env python3
"""Package a native companion binary with docs and bundled dependency licenses."""
import io
import json
import os
from pathlib import Path
import subprocess
import sys
import tarfile
import tomllib
import zipfile

root = Path(__file__).resolve().parent.parent
target = sys.argv[1]
version = tomllib.loads((root / 'Cargo.toml').read_text())['package']['version']
tag = f'zhandu-vis-v{version}'
if os.environ.get('RELEASE_TAG') and os.environ['RELEASE_TAG'] != tag:
    raise SystemExit('Release tag does not match companion version')
exe_name = 'zhandu-vis.exe' if 'windows' in target else 'zhandu-vis'
exe = root / 'target/release' / exe_name
if subprocess.check_output([str(exe), '--version'], text=True).strip() != f'zhandu-vis {version}':
    raise SystemExit('Executable version mismatch')
metadata = json.loads(subprocess.check_output(['cargo', 'metadata', '--locked', '--format-version', '1', '--manifest-path', str(root / 'Cargo.toml')]))
licenses = []
for package in sorted(metadata['packages'], key=lambda p: p['name']):
    if package['name'] == 'zhandu-vis': continue
    folder = Path(package['manifest_path']).parent
    licenses.append(f"\n{'=' * 72}\n{package['name']} {package['version']}\nSPDX: {package.get('license')}\n")
    paths = set()
    for pattern in ('LICENSE*', 'LICENCE*', 'COPYING*', 'UNLICENSE*'):
        paths.update(p for p in folder.glob(pattern) if p.is_file())
    if package.get('license_file'): paths.add(folder / package['license_file'])
    for p in sorted(paths): licenses.append(f'\n--- {p.name} ---\n{p.read_text(errors="replace")}\n')
files = {exe_name: exe.read_bytes(), 'RUST_DEPENDENCY_LICENSES.txt': ''.join(licenses).encode()}
for name in ('README.md', 'LICENSE', 'THIRD_PARTY_NOTICES.md', 'BENCHMARK.md', 'RELEASE_NOTES.md'):
    files[name] = (root / name).read_bytes()
base = f'zhandu-vis-v{version}-{target}'
dist = root / 'dist'; dist.mkdir(exist_ok=True)
if 'windows' in target:
    archive = dist / f'{base}.zip'
    with zipfile.ZipFile(archive, 'w', zipfile.ZIP_DEFLATED) as output:
        for name, content in files.items(): output.writestr(f'{base}/{name}', content)
else:
    archive = dist / f'{base}.tar.gz'
    with tarfile.open(archive, 'w:gz') as output:
        for name, content in files.items():
            info = tarfile.TarInfo(f'{base}/{name}'); info.size = len(content)
            info.mode = 0o755 if name == exe_name else 0o644
            output.addfile(info, io.BytesIO(content))
print(archive)
