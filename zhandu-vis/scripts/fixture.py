#!/usr/bin/env python3
"""Generate a portable synthetic schema-v3 cache; never scans the user's filesystem."""
import argparse, json, os, sqlite3, sys, time
from pathlib import Path

def fixture(path, files=1000, directories=100, live=False):
    path=Path(path); path.parent.mkdir(parents=True,exist_ok=True)
    root=path.parent/'fixture-root'; root.mkdir(exist_ok=True)
    if path.exists(): raise FileExistsError(path)
    def encode(value): return str(value).encode('utf-16le' if os.name=='nt' else sys.getfilesystemencoding(),errors='surrogateescape')
    c=sqlite3.connect(path)
    c.executescript('''PRAGMA application_id=0x5A445531; PRAGMA user_version=3;
      CREATE TABLE snapshots(id INTEGER PRIMARY KEY,root_key BLOB,saved INTEGER,started INTEGER,error_count INTEGER);
      CREATE TABLE nodes(snapshot INTEGER,id INTEGER,parent INTEGER,name BLOB,uid TEXT,gid TEXT,is_dir INTEGER,symlink INTEGER,dev INTEGER,ino INTEGER,allocated INTEGER,apparent INTEGER,PRIMARY KEY(snapshot,id));''')
    key=json.dumps([{'darwin':'macos','win32':'windows'}.get(sys.platform,sys.platform),list(encode(root.resolve()))]).encode()
    c.execute('INSERT INTO snapshots VALUES(1,?,?,?,0)',(key,int(time.time()),time.time_ns()))
    c.execute('INSERT INTO nodes VALUES(1,0,NULL,?,\'1000\',\'100\',1,0,0,0,4096,4096)',(encode('root'),))
    names=['Research','Projects','Datasets','Archives','Models','Experiments','Reports','Downloads']
    for i in range(directories):
        name=names[i] if i<len(names) else f'collection-{i:04}'
        c.execute('INSERT INTO nodes VALUES(1,?,0,?,\'1000\',\'100\',1,0,0,0,4096,4096)',(i+1,encode(name)))
        if live:(root/name).mkdir(exist_ok=True)
    def rows():
        for i in range(files):
            parent=i%directories+1; name=f'data-{i:07}.bin'
            # Long tail: a few large files and many small files.
            size=4096*(1+(i%97)) if i%100 else (i%31+1)*1024**3
            dev=ino=0
            if live and files<=2000:
                directory=names[parent-1] if parent<=len(names) else f'collection-{parent-1:04}'
                p=root/directory/name;p.write_bytes(b'x');os.utime(p,(time.time()-i*86400,time.time()-i*86400));stat=p.stat();dev,ino=stat.st_dev,stat.st_ino
            yield (1,directories+i+1,parent,encode(name),str(1000+i%3),str(100+i%2),0,0,dev,ino,size,size+1024)
    c.executemany('INSERT INTO nodes VALUES(?,?,?,?,?,?,?,?,?,?,?,?)',rows());c.commit();c.close()
    return path
if __name__=='__main__':
    p=argparse.ArgumentParser();p.add_argument('path');p.add_argument('--files',type=int,default=1000);p.add_argument('--directories',type=int,default=100);p.add_argument('--live',action='store_true');a=p.parse_args();fixture(a.path,a.files,a.directories,a.live)
