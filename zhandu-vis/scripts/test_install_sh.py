#!/usr/bin/env python3
"""Offline installer checks: first install, upgrade, pinning, corrupt/missing assets."""
import hashlib
import io
import os
from pathlib import Path
import platform
import subprocess
import tarfile
import tempfile

installer = Path(__file__).resolve().parent.parent / 'install.sh'
with tempfile.TemporaryDirectory(prefix='zhandu-vis-installer-') as tmp:
    root = Path(tmp)
    fixtures = root / 'fixtures'
    fixtures.mkdir()
    tools = root / 'tools'
    tools.mkdir()
    arch = 'aarch64' if platform.machine() in ('arm64', 'aarch64') else 'x86_64'
    target = arch + ('-apple-darwin' if platform.system() == 'Darwin' else '-unknown-linux-gnu')
    for version in ('v1.0.0', 'v1.0.1'):
        folder = f'zhandu-vis-{version}-{target}'
        directory = fixtures / version
        directory.mkdir()
        archive = directory / f'{folder}.tar.gz'
        with tarfile.open(archive, 'w:gz') as tar:
            content = f'#!/bin/sh\necho zhandu-vis {version[1:]}\n'.encode()
            info = tarfile.TarInfo(folder + '/zhandu-vis')
            info.mode = 0o755
            info.size = len(content)
            tar.addfile(info, io.BytesIO(content))
        (directory / 'SHA256SUMS').write_text(f'{hashlib.sha256(archive.read_bytes()).hexdigest()}  {archive.name}\n')
    curl = tools / 'curl'
    curl.write_text('''#!/usr/bin/env python3
import os, pathlib, shutil, sys
args=sys.argv[1:]
url=next(a for a in args if a.startswith('https://'))
if url.startswith('https://api.github.com/repos/zhanxw/zhandu/releases?'):
 import json
 if 'page=1' == url.split('&')[-1]:
  print(json.dumps([{'tag_name':'v9.0.0','draft':False,'prerelease':False,'body':'"tag_name": "zhandu-vis-v99.0.0"'}, {'tag_name':'zhandu-vis-v2.0.0','draft':True,'prerelease':False}, {'tag_name':'zhandu-vis-v1.9.0','draft':False,'prerelease':True}]))
 else:
  print(json.dumps([{'tag_name':'zhandu-vis-v1.0.1','draft':False,'prerelease':False,'assets':[{'name':'something'}]}]))
elif url == 'https://raw.githubusercontent.com/zhanxw/zhandu/main/install.sh':
 shutil.copyfile(pathlib.Path(os.environ['FIXTURES'])/'scanner.sh',args[args.index('-o')+1])
else:
 assert url.startswith('https://github.com/zhanxw/zhandu/releases/download/zhandu-vis-')
 version,name=url.split('/')[-2:]
 version=version.removeprefix('zhandu-vis-')
 source=pathlib.Path(os.environ['FIXTURES'])/version/name
 if not source.exists(): sys.exit(22)
 shutil.copyfile(source,args[args.index('-o')+1])
''')
    curl.chmod(0o755)
    dest = root / 'install with spaces'
    env = dict(os.environ, PATH=str(tools)+os.pathsep+os.environ['PATH'], FIXTURES=str(fixtures), ZHANDU_VIS_INSTALL_DIR=str(dest))
    env.pop('ZHANDU_VIS_VERSION', None)
    def run(version=None, success=True, combined=False):
        settings = dict(env)
        if version: settings['ZHANDU_VIS_VERSION'] = version
        result = subprocess.run(['sh', str(installer)]+(['--with-scanner'] if combined else []), env=settings, capture_output=True, text=True)
        assert (result.returncode == 0) == success, result.stdout + result.stderr
    run('zhandu-vis-v1.0.0')
    binary = dest / 'zhandu-vis'
    assert subprocess.check_output([str(binary), '--version']).strip() == b'zhandu-vis 1.0.0'
    run()
    assert subprocess.check_output([str(binary), '--version']).strip() == b'zhandu-vis 1.0.1'
    assert not (dest / 'zhandu').exists()
    (fixtures / 'scanner.sh').write_text('#!/bin/sh\nmkdir -p "$ZHANDU_INSTALL_DIR"\nprintf scanner > "$ZHANDU_INSTALL_DIR/zhandu"\n')
    run(combined=True)
    assert (dest / 'zhandu').read_text() == 'scanner'
    before = binary.read_bytes()
    (fixtures / 'scanner.sh').write_text('#!/bin/sh\nexit 1\n')
    run('v1.0.0', combined=True, success=False)
    assert binary.read_bytes() == before
    run()  # idempotent reinstall
    run('v9.9.9', success=False)
    run('../invalid', success=False)
    run('v1.0.1\n../invalid', success=False)
    manifest = fixtures / 'v1.0.1' / 'SHA256SUMS'
    good = manifest.read_text()
    manifest.write_text('0'*64 + '  ' + good.split()[1] + '\n')
    run(success=False)
    manifest.write_text('')
    run(success=False)
    assert binary.read_bytes() == before
    assert not list(dest.glob('.zhandu-vis-install.*'))
    print('PASS: install, upgrade, reinstall, pinning, missing downloads, invalid version, checksum rejection, preservation, cleanup')
