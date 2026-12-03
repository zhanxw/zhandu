#!/usr/bin/env python3
"""Real HTTP responsiveness, bounded previews, final ranking, and cancellation."""
import hashlib, json, re, signal, sqlite3, subprocess, sys, tempfile, time
from pathlib import Path
from urllib.request import Request, urlopen
from fixture import fixture

with tempfile.TemporaryDirectory(prefix='vis-progressive-') as tmp:
    db=fixture(Path(tmp)/'scan.sqlite3',1_000_000,1000)
    digest=hashlib.sha256(db.read_bytes()).digest()
    proc=subprocess.Popen([str(Path(sys.argv[1]).resolve()),'--database',str(db),'--no-open'],stdout=subprocess.PIPE,text=True)
    url=re.search(r'http://\S+',proc.stdout.readline()).group()
    base,token=url.split('/#')
    latencies=[]
    def api(route,payload=None):
        start=time.monotonic()
        req=Request(base+'/api/'+route,data=json.dumps(payload).encode() if payload is not None else None,headers={'Authorization':'Bearer '+token,'Content-Type':'application/json'})
        with urlopen(req,timeout=5) as response: value=json.load(response)
        latencies.append(time.monotonic()-start)
        return value
    def wait(job):
        start=time.monotonic();first=None;revisions=set();largest_processed=0
        while time.monotonic()-start<90:
            state=api('result')
            assert state['id']==job['id']
            preview=state['preview']
            if preview:
                if first is None:first=time.monotonic()-start
                revisions.add(state['revision'])
                assert len(preview['files'])<=512
                if preview.get('preview'):
                    assert preview['processed']>=largest_processed
                    largest_processed=preview['processed']
                    assert preview['tree']['allocated']<=preview['scope_bytes']
            api('snapshots')  # remains available while import/indexing runs
            if state['result']:
                assert 'error' not in state['result'],state
                return state['result']['data'],first,time.monotonic()-start,len(revisions)
            time.sleep(.02)
        raise AssertionError('Background work did not finish')
    try:
        final,first,elapsed,revisions=wait(api('view',{'snapshot':1,'top':True}))
        assert first is not None and first<elapsed and revisions>=2,(first,elapsed,revisions)
        with sqlite3.connect(db) as conn:
            expected=[r[0] for r in conn.execute('SELECT id FROM nodes WHERE is_dir=0 AND symlink=0 AND allocated>0 ORDER BY allocated DESC,id LIMIT 512')]
            total=conn.execute('SELECT sum(allocated) FROM nodes').fetchone()[0]
        assert [f['id'] for f in final['files']]==expected
        assert final['scope_bytes']==total and final['top']
        assert sum(f['allocated'] for f in final['files'])==final['tree']['allocated']
        # Supersede an active import; only the replacement request may publish.
        old=api('view',{'snapshot':1,'top':True,'refresh':True})
        while not api('result')['preview']:time.sleep(.01)
        new=api('view',{'snapshot':1,'top':True,'kind':'uid','owner':'1001'})
        filtered,_,_,_=wait(new)
        with sqlite3.connect(db) as conn:
            expected=[r[0] for r in conn.execute("SELECT id FROM nodes WHERE is_dir=0 AND symlink=0 AND uid='1001' AND allocated>0 ORDER BY allocated DESC,id LIMIT 512")]
        assert [f['id'] for f in filtered['files']]==expected
        assert max(latencies)<3, max(latencies)
        assert hashlib.sha256(db.read_bytes()).digest()==digest
        print(json.dumps({'first_preview_seconds':round(first,3),'complete_seconds':round(elapsed,3),'preview_revisions':revisions,'max_http_seconds':round(max(latencies),3),'top_512_exact':True,'superseded_import':True,'source_unchanged':True},indent=2))
        api('view',{'snapshot':1,'top':True,'refresh':True})
        while not api('result')['preview']:time.sleep(.01)
        stop_start=time.monotonic();proc.send_signal(signal.SIGINT);proc.wait(timeout=1.5)
        print('Ctrl-C during import: %.3f s' % (time.monotonic()-stop_start))
    finally:
        if proc.poll() is None:
            proc.send_signal(signal.SIGINT);proc.wait(timeout=2)
