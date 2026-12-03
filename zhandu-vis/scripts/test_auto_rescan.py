#!/usr/bin/env python3
"""Exercise server-owned freshness scheduling with a real cache and controlled scanner."""
import json, os, pathlib, sqlite3, subprocess, sys, tempfile, time, urllib.request
viewer, scanner = map(os.path.abspath, sys.argv[1:3])
with tempfile.TemporaryDirectory(prefix='vis-auto-') as tmp:
    tmp=pathlib.Path(tmp); root=tmp/'root'; root.mkdir(); (root/'one').write_text('data')
    db=tmp/'cache.sqlite'; log=tmp/'calls'
    subprocess.run([scanner,str(root),'--scan-only','--no-journal','--cache-db',str(db)],check=True,capture_output=True)
    fake=tmp/'scanner'
    fake.write_text('#!'+sys.executable+'\nimport time\nfrom pathlib import Path\np=Path('+repr(str(log))+')\np.write_text(p.read_text()+"call\\n" if p.exists() else "call\\n")\ntime.sleep(1)\nraise SystemExit(1)\n');fake.chmod(0o755)
    def age(seconds,partial=False):
        with sqlite3.connect(db) as c:c.execute('UPDATE snapshots SET saved=?, interrupted=?',(int(time.time())-seconds,int(partial)))
    def run(options,check):
        p=subprocess.Popen([viewer,'--database',str(db),'--scanner',str(fake),'--no-open',*options],stdout=subprocess.PIPE,stderr=subprocess.DEVNULL,text=True)
        try:
            url=p.stdout.readline().strip().split(' ',1)[1];origin,token=url.split('/#')
            def api(route,body=None):
                req=urllib.request.Request(origin+'/api/'+route,data=None if body is None else json.dumps(body).encode(),headers={'Authorization':'Bearer '+token,'Content-Type':'application/json'})
                return json.load(urllib.request.urlopen(req,timeout=2))
            def view():api('view',{'snapshot':api('snapshots')[0]['id'],'top':True})
            check(api,view)
        finally:p.terminate();p.wait(timeout=3)
    def until(api,predicate):
        deadline=time.monotonic()+8
        while time.monotonic()<deadline:
            s=api('rescan')
            if predicate(s):return s
            time.sleep(.1)
        raise AssertionError(s)
    age(7200)
    def stale(api,view):
        time.sleep(1.2);assert not log.exists(), 'unviewed root was scanned'
        api('auto-rescan',{'paused':True});view();time.sleep(1.4);assert not log.exists()
        api('auto-rescan',{'paused':False})
        until(api,lambda s:s['running']);assert api('result')['id']>0
        s=until(api,lambda s:s['attempts']==1 and not s['running'])
        assert s['next_due']>=int(time.time())+295
        for _ in range(3):view()
        time.sleep(1.2);assert log.read_text().count('call')==1,'failure retry storm'
    run([],stale)
    log.unlink();age(30)
    def fresh(api,view):view();time.sleep(1.5);assert not log.exists()
    run([],fresh)
    age(7200);run(['--rescan-after','6h'],fresh);run(['--no-auto-rescan'],fresh)
    age(0,True)
    def partial(api,view):view();s=until(api,lambda s:s['attempts']==1);assert s['last_completed'] is None
    run([],partial)
print('PASS: default 1h, custom 6h, opt-out, viewed roots only, pause/resume, partial freshness, failure cooldown, responsive APIs')
