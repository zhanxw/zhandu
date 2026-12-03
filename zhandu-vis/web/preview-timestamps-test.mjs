import {chromium} from '@playwright/test';
import {spawn,execFileSync} from 'node:child_process';
import {mkdtempSync,rmSync,realpathSync} from 'node:fs';
import {tmpdir} from 'node:os';
import path from 'node:path';
import {fileURLToPath} from 'node:url';
import assert from 'node:assert/strict';
const dir=path.dirname(fileURLToPath(import.meta.url)),temp=mkdtempSync(path.join(tmpdir(),'vis-progressive-browser-'));
const binary=process.env.VIS_BINARY||path.join(dir,'../target/release/zhandu-vis'+(process.platform==='win32'?'.exe':''));
const db=path.join(temp,'fixture.sqlite3');
execFileSync(process.env.PYTHON||'python3',[path.join(dir,'../scripts/fixture.py'),db,'--files','600','--directories','8','--live']);
const server=spawn(binary,['--database',db,'--no-open'],{env:{...process.env,ZHANDU_VIS_TEST_METADATA_DELAY_MS:'100',ZHANDU_VIS_TEST_INDEX_DELAY_MS:'10000'}});let browser;
try {
 const url=await new Promise((resolve,reject)=>{let text='';server.stdout.on('data',chunk=>{text+=chunk;const match=text.match(/http:\/\/[^\s]+/);if(match)resolve(match[0]);});server.on('error',reject);server.on('exit',code=>reject(Error('Server exited '+code)));});
 browser=await chromium.launch({headless:true,...(process.env.VIS_BROWSER?{executablePath:process.env.VIS_BROWSER}:{})});
 const page=await browser.newPage(),errors=[];let views=0;
 page.on('pageerror',e=>errors.push(e.message));page.on('request',r=>{if(r.url().endsWith('/api/view'))views++;});
 await page.goto(url);
 await page.waitForFunction(()=>document.querySelector('#status').textContent.includes('Indexing private'),null,{timeout:15000});
 await page.click('[data-lens="scatter"]');
 await page.waitForFunction(()=>document.querySelectorAll('#chart circle[data-state="ready"]').length>=3,null,{timeout:2500});
 const origin=new URL(url).origin,token=new URL(url).hash.slice(1);
 async function result(){return (await (await fetch(origin+'/api/result',{headers:{Authorization:'Bearer '+token}})).json());}
 let state=await result();
 assert.ok(state.progress.includes('Indexing private'),'timestamps waited until indexing finished');
 assert.equal(state.result,null);assert.equal(state.preview.preview,true);
 assert.equal(views,1,'selecting scatter restarted the import');
 assert.match(state.metadata_progress,/ready.*queued.*reading/);
 const first=state.preview.files.find(f=>f.modified!=null);
 assert.ok(first.path.startsWith(realpathSync(temp)), 'preview needs full native path');
 const point=page.locator(`#chart circle[data-file-id="${first.id}"]`);
 await point.dispatchEvent('mousemove',{clientX:300,clientY:300});
 assert.ok((await page.locator('#tooltip').textContent()).includes(first.path));
 assert.ok((await point.locator('title').textContent()).includes(first.path));
 assert.equal(await page.locator('[data-lens="scatter"] span').textContent(),'Fossils & Dust');
 assert.equal(await page.locator('[data-lens="scatter"] small').textContent(),'Age × Size Log-Scatter Plot');
 assert.equal((await page.request.get(new URL('/favicon.svg',url).href)).status(),200);
 const priority=state.preview.files.filter(f=>f.modified==null).at(-1).id;
 await page.locator(`#chart circle[data-file-id="${priority}"]`).dispatchEvent('click');
 await page.waitForFunction(id=>document.querySelector(`#chart circle[data-file-id="${id}"][data-state="ready"]`),priority,{timeout:1500});
 assert.ok((await result()).progress.includes('Indexing private'));
 const rejected=await fetch(origin+'/api/metadata',{method:'POST',headers:{Authorization:'Bearer '+token,'Content-Type':'application/json'},body:JSON.stringify({enabled:true,priority:99999999})});
 assert.equal(rejected.status,400);
 await page.waitForFunction(()=>!document.querySelector('#snapshot-info').textContent.includes('Preview ·'),null,{timeout:15000});
 state=await result();
 assert.equal(state.preview.files.find(f=>f.id===first.id).modified,first.modified,'completed timestamp was lost at final view transition');
 await page.click('[data-lens="sankey"]');
 await page.waitForFunction(()=>document.querySelector('#status').textContent.includes('Saved snapshot'),null,{timeout:1500});
 assert.deepEqual(errors,[]);
 console.log('PASS: timestamps arrive during indexing, scatter does not restart import, clicked pending file gets priority, invalid priority rejected, timestamps retained at final transition, lens switching');
} finally {
 if(browser)await browser.close();
 if(server.exitCode===null){const ended=new Promise(resolve=>server.once('exit',resolve));server.kill('SIGINT');await ended;}
 rmSync(temp,{recursive:true,force:true});
}
