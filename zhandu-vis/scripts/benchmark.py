#!/usr/bin/env python3
"""Bounded-response and sampled-RSS benchmark against a synthetic million-file cache."""
import argparse, signal, hashlib, json, os, re, subprocess, tempfile, threading, time, urllib.request
from pathlib import Path
from fixture import fixture

def run(binary, count, directories=1000):
    with tempfile.TemporaryDirectory(prefix='zhandu-vis-bench-') as temp:
        db=fixture(Path(temp)/'scan.sqlite3',count,directories)
        before=hashlib.sha256(db.read_bytes()).hexdigest()
        proc=subprocess.Popen([str(Path(binary).resolve()),'--database',str(db),'--no-open'],stdout=subprocess.PIPE,text=True)
        line=proc.stdout.readline();url=re.search(r'http://\S+',line).group();base,token=url.split('/#');peak=[0];stop=threading.Event()
        def sample():
            while not stop.wait(.1):
                try:peak[0]=max(peak[0],int(subprocess.check_output(['ps','-o','rss=','-p',str(proc.pid)],text=True).strip())*1024)
                except (ValueError,subprocess.CalledProcessError,FileNotFoundError):pass
        thread=threading.Thread(target=sample);thread.start()
        def api(route,payload=None):
            req=urllib.request.Request(base+'/api/'+route,data=json.dumps(payload).encode() if payload is not None else None,headers={'Authorization':'Bearer '+token,'Content-Type':'application/json'})
            with urllib.request.urlopen(req,timeout=30) as r:return json.load(r)
        def view(**kw):
            start=time.monotonic();job=api('view',{'snapshot':1,**kw})
            while True:
                result=api('result')
                if result['id']==job['id'] and result['result']:
                    if 'error' in result['result']:raise RuntimeError(result['result'])
                    return time.monotonic()-start,result['result']['data']
                time.sleep(.05)
        try:
            initial,tree=view();nav,_=view(node=1);filtered,filtered_tree=view(kind='uid',owner='1001');files,file_tree=view(kind='uid',owner='1001',files=True)
            def nodes(t):return 1+sum(nodes(c) for c in t['children'])
            assert len(file_tree['files'])<=512 and nodes(tree['tree'])<=603
            assert hashlib.sha256(db.read_bytes()).hexdigest()==before,'Source database changed'
            report={'files':count,'directories':directories,'initial_import_and_view_seconds':round(initial,3),'navigation_seconds':round(nav,3),'owner_filter_seconds':round(filtered,3),'large_file_view_seconds':round(files,3),'sampled_peak_rss_mib':round(peak[0]/1024**2,2),'hierarchy_nodes':nodes(tree['tree']),'hierarchy_response_bytes':len(json.dumps(tree).encode()),'file_rows':len(file_tree['files']),'source_unchanged':True}
            print(json.dumps(report,indent=2));return report
        finally:
            stop.set();thread.join();proc.send_signal(signal.SIGINT);proc.wait(timeout=10)
if __name__=='__main__':
    p=argparse.ArgumentParser();p.add_argument('binary');p.add_argument('--files',type=int,default=1000000);p.add_argument('--directories',type=int,default=1000);a=p.parse_args();run(a.binary,a.files,a.directories)
