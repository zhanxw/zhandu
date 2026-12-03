#!/usr/bin/env python3
"""Exercise real listeners and authentication against synthetic data only."""
import http.client
import json
import re
import signal
import socket
import subprocess
import sys
import tempfile
from pathlib import Path
from urllib.parse import urlsplit
from fixture import fixture

binary = str(Path(sys.argv[1]).resolve())
with tempfile.TemporaryDirectory(prefix='zhandu-vis-network-') as temp:
    database = fixture(Path(temp) / 'cache.sqlite3', 30, 3)
    for bind in (None, 'localhost', '0.0.0.0'):
        command = [binary, '--database', str(database), '--no-open']
        if bind:
            command += ['--host', bind]
        process = subprocess.Popen(command, stdout=subprocess.PIPE, text=True)
        try:
            line = process.stdout.readline()
            match = re.search(r'http://\S+', line)
            assert match, f'No browser URL: {line}'
            url = urlsplit(match.group())
            assert url.hostname == '127.0.0.1', url
            authority = f'disk-server.local:{url.port}' if bind == '0.0.0.0' else f'localhost:{url.port}'
            def request(route, token=None, origin=None, host=authority, connect='127.0.0.1', body=None):
                client = http.client.HTTPConnection(connect, url.port, timeout=10)
                headers = {'Host': host}
                if token is not None: headers['Authorization'] = 'Bearer ' + token
                if origin is not None: headers['Origin'] = origin
                method = 'POST' if body is not None else 'GET'
                client.request(method, route, body=json.dumps(body) if body is not None else None, headers=headers)
                response = client.getresponse(); status = response.status; response.read(); client.close()
                return status
            assert request('/') == 200
            for route in ['/api/snapshots', '/api/result', '/api/view']:
                body = {'snapshot': 1} if route == '/api/view' else None
                assert request(route, body=body) == 403
                assert request(route, 'wrong-token', body=body) == 403
                assert request(route, url.fragment, 'http://evil.example', body=body) == 403
                assert request(route, url.fragment, f'http://{authority}', body=body) in (200, 202)
            assert request('/api/snapshots', url.fragment, host='bad/path:123') == 403
            if bind != '0.0.0.0':
                assert request('/api/snapshots', url.fragment, host=f'foreign.example:{url.port}') == 403
            else:
                # Connecting a UDP socket selects a local route without sending packets.
                probe = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
                try:
                    probe.connect(('192.0.2.1', 9)); lan = probe.getsockname()[0]
                except OSError:
                    lan = None
                finally:
                    probe.close()
                if lan and not lan.startswith('127.'):
                    host = f'{lan}:{url.port}'
                    assert request('/api/snapshots', url.fragment, f'http://{host}', host=host, connect=lan) == 200
                    print('Wildcard listener accepts requests through a non-loopback interface.')
            print(f'{bind or "default"}: token, authority, and origin checks passed')
        finally:
            process.send_signal(signal.SIGINT)
            process.wait(timeout=10)
