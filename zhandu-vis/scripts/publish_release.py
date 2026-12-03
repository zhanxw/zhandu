#!/usr/bin/env python3
"""Publish only after all five native packages have passed their build jobs."""
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tomllib

root = Path(__file__).resolve().parent.parent
version = tomllib.loads((root / 'Cargo.toml').read_text())['package']['version']
tag = f'zhandu-vis-v{version}'
if os.environ['RELEASE_TAG'] != tag: raise SystemExit('Release version mismatch')
dist = root / 'dist'
targets = ['x86_64-unknown-linux-gnu', 'aarch64-unknown-linux-gnu', 'x86_64-apple-darwin', 'aarch64-apple-darwin', 'x86_64-pc-windows-msvc']
archives = [dist / f'zhandu-vis-v{version}-{target}{".zip" if "windows" in target else ".tar.gz"}' for target in targets]
for p in archives:
    if not p.is_file() or not p.stat().st_size: raise SystemExit(f'Missing archive: {p}')
checksums = dist / 'SHA256SUMS'
checksums.write_text(''.join(f'{hashlib.sha256(p.read_bytes()).hexdigest()}  {p.name}\n' for p in sorted(archives)))
# Keep the primary zhandu release as "latest" so existing installers stay correct.
existing = subprocess.run(['gh', 'release', 'view', tag, '--json', 'isDraft'], capture_output=True, text=True)
if existing.returncode == 0:
    if not json.loads(existing.stdout)['isDraft']: raise SystemExit('Refusing to replace a published release')
else:
    subprocess.run(['gh', 'release', 'create', tag, '--verify-tag', '--draft', '--latest=false', '--title', f'zhandu-vis v{version}', '--notes-file', str(root / 'RELEASE_NOTES.md')], check=True)
subprocess.run(['gh', 'release', 'upload', tag, *map(str, archives), str(checksums), '--clobber'], check=True)
release = json.loads(subprocess.check_output(['gh', 'release', 'view', tag, '--json', 'assets']))
if {a['name'] for a in release['assets']} != {p.name for p in archives} | {'SHA256SUMS'}:
    raise SystemExit('Release assets incomplete; leaving draft unpublished')
subprocess.run(['gh', 'release', 'edit', tag, '--draft=false', '--latest=false'], check=True)
