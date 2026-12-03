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
execFileSync(process.env.PYTHON||'python3',[path.join(dir,'../scripts/fixture.py'),db,'--files','1000000','--directories','1000']);
const server=spawn(binary,['--database',db,'--no-open']);let browser;
try {
 const url=await new Promise((resolve,reject)=>{let text='';server.stdout.on('data',chunk=>{text+=chunk;const match=text.match(/http:\/\/[^\s]+/);if(match)resolve(match[0]);});server.on('error',reject);server.on('exit',code=>reject(Error('Server exited '+code)));});
 browser=await chromium.launch({headless:true,...(process.env.VIS_BROWSER?{executablePath:process.env.VIS_BROWSER}:{})});
 const page=await browser.newPage(),errors=[];let views=0;
 page.on('pageerror',e=>errors.push(e.message));page.on('request',r=>{if(r.url().endsWith('/api/view'))views++;});
 await page.goto(url);
 await page.waitForFunction(()=>document.querySelector('#snapshot-info').textContent.includes('Preview ·'),null,{timeout:60000});
 assert.ok(await page.locator('#chart svg').count());
 await page.click('#pause');
 const frozen=await page.locator('#total').textContent();
 await page.click('[data-lens="icicle"]');
 assert.equal(await page.locator('#lens-title').textContent(),'Icicle');
 assert.equal(views,1,'lens change during import restarted work');
 const origin=new URL(url).origin,token=new URL(url).hash.slice(1);
 let final;
 const deadline=Date.now()+90000;
 while(Date.now()<deadline){const state=await (await fetch(origin+'/api/result',{headers:{Authorization:'Bearer '+token}})).json();if(state.result){assert.ok(!state.result.error,JSON.stringify(state.result));final=state.result.data;break;}await new Promise(r=>setTimeout(r,50));}
 assert.ok(final,'background work never completed');
 await page.waitForTimeout(600);
 assert.equal(await page.locator('#total').textContent(),frozen,'paused chart changed');
 await page.click('#pause');
 await page.waitForFunction(()=>!document.querySelector('#snapshot-info').textContent.includes('Preview ·'));
 assert.ok((await page.locator('#total-label').textContent()).includes('selected files'));
 await page.selectOption('#scope','all');
 await page.waitForFunction(()=>document.querySelector('#total-label').textContent.includes('in this view'));
 assert.deepEqual(errors,[]);
 console.log('PASS: visible preview before completion, responsive lens switch, pause freezes chart while import completes, resume uses latest data, all-entries scope');
} finally {
 if(browser)await browser.close();
 if(server.exitCode===null){const ended=new Promise(resolve=>server.once('exit',resolve));server.kill('SIGINT');await ended;}
 rmSync(temp,{recursive:true,force:true});
}
