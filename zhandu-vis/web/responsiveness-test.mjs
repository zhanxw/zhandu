import {chromium} from '@playwright/test';
import {spawn,execFileSync} from 'node:child_process';
import {mkdtempSync,rmSync} from 'node:fs';
import {tmpdir} from 'node:os';
import path from 'node:path';
import {fileURLToPath} from 'node:url';
import assert from 'node:assert/strict';
const dir=path.dirname(fileURLToPath(import.meta.url)),temp=mkdtempSync(path.join(tmpdir(),'vis-progressive-browser-'));
const binary=process.env.VIS_BINARY||path.join(dir,'../target/release/zhandu-vis'+(process.platform==='win32'?'.exe':''));
const db=path.join(temp,'fixture.sqlite3');
execFileSync(process.env.PYTHON||'python3',[path.join(dir,'../scripts/fixture.py'),db,'--files','600','--directories','8','--live']);
const server=spawn(binary,['--database',db,'--no-open'],{env:{...process.env,ZHANDU_VIS_TEST_METADATA_DELAY_MS:'2000'}});let browser;
try {
 const url=await new Promise((resolve,reject)=>{let text='';server.stdout.on('data',chunk=>{text+=chunk;const match=text.match(/http:\/\/[^\s]+/);if(match)resolve(match[0]);});server.on('error',reject);server.on('exit',code=>reject(Error('Server exited '+code)));});
 browser=await chromium.launch({headless:true,...(process.env.VIS_BROWSER?{executablePath:process.env.VIS_BROWSER}:{})});
 const page=await browser.newPage(),errors=[];let views=0;
 page.on('pageerror',e=>errors.push(e.message));page.on('request',r=>{if(r.url().endsWith('/api/view'))views++;});
 await page.goto(url);
 await page.waitForFunction(()=>document.querySelector('#status').textContent.includes('Saved snapshot'));
 await page.click('[data-lens="scatter"]');
 await page.waitForFunction(()=>document.querySelector('#status').textContent.includes('Reading live timestamps'));
 const origin=new URL(url).origin,token=new URL(url).hash.slice(1);
 const state=await (await fetch(origin+'/api/result',{headers:{Authorization:'Bearer '+token}})).json();
 assert.equal(state.result,null,'test must switch while metadata is still running');
 const start=Date.now();
 await page.click('[data-lens="sankey"]');
 await page.waitForFunction(()=>document.querySelector('#lens-title').textContent==='Sankey' && document.querySelector('#status').textContent.includes('Saved snapshot'),null,{timeout:1500});
 assert.ok(await page.locator('#chart path').count());
 assert.ok(Date.now()-start<1500,'lens switch waited for blocked metadata');
 // A burst of requests must always replace pending work, never return busy.
 let last;
 for(let i=0;i<20;i++) {
  const response=await fetch(origin+'/api/view',{method:'POST',headers:{Authorization:'Bearer '+token,'Content-Type':'application/json'},body:JSON.stringify({snapshot:1,top:true,metadata:i<19,files:true})});
  assert.equal(response.status,202);last=await response.json();
 }
 const deadline=Date.now()+1500;let completed=false;
 while(Date.now()<deadline){const result=await (await fetch(origin+'/api/result',{headers:{Authorization:'Bearer '+token}})).json();if(result.id===last.id&&result.result){assert.ok(!result.result.error);completed=true;break;}await new Promise(r=>setTimeout(r,20));}
 assert.ok(completed,'latest cached-size view waited behind timestamp jobs');
 await page.click('[data-lens="scatter"]');
 await page.waitForFunction(()=>document.querySelector('#status').textContent.includes('Reading live timestamps'));
 await page.click('[data-lens="icicle"]');
 await page.waitForFunction(()=>document.querySelector('#status').textContent.includes('Saved snapshot'),null,{timeout:1500});
 await page.waitForTimeout(2500);
 assert.equal(await page.locator('#lens-title').textContent(),'Icicle');
 assert.ok((await page.locator('#status').textContent()).includes('Saved snapshot'),'late metadata overwrote selected lens');
 await page.click('[data-lens="scatter"]');
 await page.waitForFunction(()=>document.querySelector('#status').textContent.includes('Reading live timestamps'));
 const stopStart=Date.now();
 const exited=new Promise(resolve=>server.once('exit',resolve));server.kill('SIGINT');
 await Promise.race([exited,new Promise((_,reject)=>setTimeout(()=>reject(Error('Ctrl-C waited for metadata')),1500))]);
 assert.ok(Date.now()-stopStart<1500);
 assert.deepEqual(errors,[]);
 console.log('PASS: switching scatter to Sankey/icicle while metadata is delayed, latest-request priority under burst load, stale timestamp results ignored, prompt Ctrl-C during metadata');
} finally {
 if(browser)await browser.close();
 if(server.exitCode===null){const ended=new Promise(resolve=>server.once('exit',resolve));server.kill('SIGINT');await ended;}
 rmSync(temp,{recursive:true,force:true});
}
