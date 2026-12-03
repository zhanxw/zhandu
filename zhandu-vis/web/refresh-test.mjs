import {chromium} from '@playwright/test';
import {spawn,execFileSync} from 'node:child_process';
import {mkdtempSync,mkdirSync,writeFileSync,rmSync} from 'node:fs';
import {tmpdir} from 'node:os';
import path from 'node:path';
import {fileURLToPath} from 'node:url';
import assert from 'node:assert/strict';
const dir=path.dirname(fileURLToPath(import.meta.url)),temp=mkdtempSync(path.join(tmpdir(),'vis-refresh-'));
const suffix=process.platform==='win32'?'.exe':'';
const scanner=process.env.SCAN_BINARY||path.resolve(dir,'../../target/debug/zhandu'+suffix);
const viewer=process.env.VIS_BINARY||path.resolve(dir,'../target/debug/zhandu-vis'+suffix);
const root=path.join(temp,'root'),db=path.join(temp,'cache.sqlite');
mkdirSync(path.join(root,'nested'),{recursive:true});mkdirSync(path.join(root,'skip'));
writeFileSync(path.join(root,'nested','one.txt'),Buffer.alloc(8192));writeFileSync(path.join(root,'skip','ignored'),Buffer.alloc(8192));
function scan(){execFileSync(scanner,[root,'--scan-only','--no-journal','--exclude','skip','--cache-db',db],{stdio:'pipe'});}
scan();
let server,browser;
async function start(allow){
 server=spawn(viewer,['--database',db,'--no-open',...(allow?['--scanner',scanner]:['--no-auto-rescan'])]);
 return await new Promise((resolve,reject)=>{let s='';server.stdout.on('data',c=>{s+=c;const m=s.match(/http:\/\/\S+/);if(m)resolve(m[0]);});server.on('error',reject);server.on('exit',c=>reject(Error('Exit '+c)));});
}
async function stop(){if(server?.exitCode===null){const done=new Promise(r=>server.once('exit',r));server.kill('SIGINT');await done;}}
try{
 let url=await start(false);
 let origin=new URL(url).origin,token=new URL(url).hash.slice(1);
 async function api(route,body){return fetch(origin+'/api/'+route,{method:body?'POST':'GET',headers:{Authorization:'Bearer '+token,'Content-Type':'application/json'},...(body?{body:JSON.stringify(body)}:{})});}
 let snapshots=await (await api('snapshots')).json();
 assert.equal((await api('rescan',{snapshot:snapshots[0].id})).status,400);
 await stop();url=await start(true);origin=new URL(url).origin;token=new URL(url).hash.slice(1);
 browser=await chromium.launch({headless:true,...(process.env.VIS_BROWSER?{executablePath:process.env.VIS_BROWSER}:{})});
 const page=await browser.newPage(),errors=[];page.on('pageerror',e=>errors.push(e.message));
 await page.goto(url);await page.waitForFunction(()=>document.querySelector('#status').textContent.includes('Saved snapshot'));
 await page.selectOption('#scope','all');await page.waitForFunction(()=>document.querySelector('#status').textContent.includes('Saved snapshot'));
 await page.locator('#rows button').filter({hasText:'nested'}).click();
 await page.waitForFunction(()=>document.querySelector('#breadcrumbs').textContent.includes('nested')&&document.querySelector('#status').textContent.includes('Saved snapshot'));
 const before=await (await api('snapshots')).json();
 mkdirSync(path.join(root,'aaa'));writeFileSync(path.join(root,'aaa','first'),Buffer.alloc(4096));writeFileSync(path.join(root,'nested','two.txt'),Buffer.alloc(16384));execFileSync(process.env.PYTHON||'python3',['-c',"import sqlite3,sys; c=sqlite3.connect(sys.argv[1]); c.execute('UPDATE snapshots SET saved=saved-7200'); c.commit()",db]);
 await page.waitForFunction(()=>document.querySelector('#rows').textContent.includes('two.txt'),null,{timeout:20000});
 const after=await (await api('snapshots')).json();assert.notEqual(before[0].generation,after[0].generation);
 await page.waitForFunction(()=>document.querySelector('#rows').textContent.includes('two.txt'),null,{timeout:20000});
 assert.ok((await page.locator('#breadcrumbs').textContent()).includes('nested'),'directory not retained by path');
 writeFileSync(path.join(root,'nested','three.txt'),Buffer.alloc(32768));
 await page.click('#rescan');
 await page.waitForFunction(()=>document.querySelector('#rows').textContent.includes('three.txt'),null,{timeout:30000});
 assert.ok((await page.locator('#breadcrumbs').textContent()).includes('nested'));
 // The command uses saved excludes, not arbitrary request parameters.
 const state=await (await api('result')).json();assert.ok(!JSON.stringify(state).includes('ignored'));
 const excluded=execFileSync(process.env.PYTHON||'python3',['-c',"import sqlite3,sys; print(sqlite3.connect(sys.argv[1]).execute('SELECT COUNT(*) FROM nodes WHERE name=?',(b'ignored',)).fetchone()[0])",db],{encoding:'utf8'}).trim();assert.equal(excluded,'0');
 rmSync(path.join(root,'nested'),{recursive:true});scan();
 await page.waitForFunction(()=>document.querySelectorAll('#breadcrumbs button').length===1&&document.querySelector('#rows').textContent.includes('aaa'),null,{timeout:20000});
 assert.deepEqual(errors,[]);
 console.log('PASS: headless cache writes, rescan opt-in, external snapshot detection, path-preserving refresh, rescan button');
}finally{if(browser)await browser.close();await stop();rmSync(temp,{recursive:true,force:true});}
