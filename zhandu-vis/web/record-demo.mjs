// Record a real browser walkthrough against a synthetic cache. Requires Playwright Chromium.
import {chromium} from '@playwright/test';
import {spawn,execFileSync} from 'node:child_process';
import {mkdtempSync,rmSync,mkdirSync,writeFileSync} from 'node:fs';
import {tmpdir} from 'node:os';
import path from 'node:path';
import {fileURLToPath} from 'node:url';
const here=path.dirname(fileURLToPath(import.meta.url));
const out=path.resolve(process.argv[2]||'/tmp/zhandu-vis-demo');mkdirSync(out,{recursive:true});
const temp=mkdtempSync(path.join(tmpdir(),'disk-atlas-')),db=path.join(temp,'sample.sqlite3');
execFileSync(process.env.PYTHON||'python3',[path.join(here,'../scripts/fixture.py'),db,'--files','600','--directories','8','--live']);
execFileSync(process.env.PYTHON||'python3',['-c',"import sqlite3,sys; c=sqlite3.connect(sys.argv[1]); c.execute('UPDATE nodes SET allocated=(1+id%41)*16777216, apparent=(1+id%41)*16777216 WHERE is_dir=0'); c.commit()",db]);
const binary=process.env.VIS_BINARY||path.join(here,'../target/release/zhandu-vis'+(process.platform==='win32'?'.exe':''));
const server=spawn(binary,['--database',db,'--no-open']);server.stderr.pipe(process.stderr);let browser;
try {
 const url=await new Promise((resolve,reject)=>{let text='';server.stdout.on('data',d=>{text+=d;const m=text.match(/http:\/\/[^\s]+/);if(m)resolve(m[0]);});server.on('error',reject);server.on('exit',c=>reject(Error('Viewer exited '+c)));});
 browser=await chromium.launch({headless:true,...(process.env.VIS_BROWSER?{executablePath:process.env.VIS_BROWSER}:{})});
 const context=await browser.newContext({viewport:{width:1280,height:800},recordVideo:{dir:out,size:{width:1280,height:800}}});
 const began=Date.now(),page=await context.newPage();
 await page.goto(url);await page.waitForFunction(()=>document.querySelector('#status').textContent.includes('Saved snapshot'));
 await page.evaluate(()=>{document.body.style.zoom='.8';window.scrollTo(0,170);});await page.waitForTimeout(300);
 const start=(Date.now()-began)/1000;
 await page.screenshot({path:path.join(out,'poster.png')});
 await page.waitForTimeout(1100);
 for(const lens of ['sunburst','icicle','packing','voronoi','sankey','scatter','hilbert']){
  await page.locator(`[data-lens="${lens}"]`).click();
  if(lens==='voronoi')await page.waitForFunction(()=>document.querySelector('#coverage').textContent.startsWith('Weighted Voronoi'));
  if(['scatter','hilbert'].includes(lens))await page.waitForFunction(()=>document.querySelector('#status').textContent.includes('Saved snapshot'));
  await page.waitForTimeout(850);
 }
 await page.locator('[data-lens="treemap"]').click();await page.selectOption('#kind','uid');await page.fill('#owner','1001');await page.click('#apply');
 await page.waitForFunction(()=>document.querySelector('#snapshot-info').textContent.includes('User 1001'));await page.waitForTimeout(850);
 await page.locator('#rows button').first().click();await page.waitForFunction(()=>document.querySelectorAll('#breadcrumbs button').length===2);await page.evaluate(()=>window.scrollTo(0,170));await page.waitForTimeout(1300);
 const end=(Date.now()-began)/1000;
 const video=page.video();await context.close();const videoPath=await video.path();writeFileSync(path.join(out,'timing.json'),JSON.stringify({video:videoPath,start,duration:end-start},null,2));console.log(JSON.stringify({video:videoPath,start,duration:end-start}));
}finally{if(browser)await browser.close();if(server.exitCode===null){const ended=new Promise(r=>server.once('exit',r));server.kill('SIGINT');await ended;}rmSync(temp,{recursive:true,force:true});}
