import {chromium} from '@playwright/test';
import {spawn,execFileSync} from 'node:child_process';
import {mkdtempSync,rmSync,readFileSync,mkdirSync} from 'node:fs';
import {tmpdir} from 'node:os';
import path from 'node:path';
import {fileURLToPath} from 'node:url';
import assert from 'node:assert/strict';
const dir=path.dirname(fileURLToPath(import.meta.url)),temp=mkdtempSync(path.join(tmpdir(),'zhandu-vis-browser-'));
const binary=process.env.VIS_BINARY||path.join(dir,'../target/release/zhandu-vis'+(process.platform==='win32'?'.exe':''));
const db=path.join(temp,'demo.sqlite3');
execFileSync(process.env.PYTHON||'python3',[path.join(dir,'../scripts/fixture.py'),db,'--files','600','--directories','8','--live']);
const before=readFileSync(db);const server=spawn(binary,['--database',db,'--no-open',...(process.env.VIS_HOST?['--host',process.env.VIS_HOST]:[])]);
server.stderr.on('data',d=>process.stderr.write(d));
let browser;
try {
 const url=await new Promise((resolve,reject)=>{let text='';server.stdout.on('data',chunk=>{text+=chunk;const match=text.match(/http:\/\/[^\s]+/);if(match)resolve(match[0]);});server.on('error',reject);server.on('exit',code=>reject(Error('Server exited '+code)));});
 browser=await chromium.launch({headless:true,...(process.env.VIS_BROWSER?{executablePath:process.env.VIS_BROWSER}:{})});
 const page=await browser.newPage({viewport:{width:1440,height:1100}}),errors=[],external=[];
 page.on('pageerror',e=>errors.push(e.message));page.on('request',r=>{if(!r.url().startsWith(new URL(url).origin))external.push(r.url());});
 await page.goto(url);await page.waitForFunction(()=>document.querySelector('#status').textContent.includes('Saved snapshot'),null,{timeout:60000});
 const output=process.env.VIS_SCREENSHOTS;if(output)mkdirSync(output,{recursive:true});
 for(const key of ['treemap','sunburst','icicle','packing','voronoi','sankey','scatter','hilbert']) {
  await page.locator(`[data-lens="${key}"]`).click();
  if(key==='voronoi')await page.waitForFunction(()=>document.querySelector('#coverage').textContent.startsWith('Weighted Voronoi'),null,{timeout:15000});
  if(['scatter','hilbert'].includes(key))await page.waitForFunction(()=>document.querySelector('#status').textContent.includes('Saved snapshot'));
  await page.waitForTimeout(100);
  assert.ok(await page.locator('#chart svg').count(),key+' missing chart');
  assert.equal(await page.locator('#chart [d*="NaN"],#chart [width="NaN"],#chart [height="NaN"]').count(),0,key+' invalid geometry');
  const marks=await page.locator('#chart path,#chart rect,#chart circle').count();assert.ok(marks>0,key+' empty');
  assert.ok(marks<2000,key+' unbounded SVG');
  console.log(key+': '+marks+' shapes');
  if(output)await page.screenshot({path:path.join(output,key+'.png'),fullPage:true});
 }
 await page.locator('[data-lens="treemap"]').click();
 await page.locator('#rows button').first().click();await page.waitForFunction(()=>document.querySelectorAll('#breadcrumbs button').length===2);
 await page.locator('#breadcrumbs button').first().click();await page.waitForFunction(()=>document.querySelectorAll('#breadcrumbs button').length===1);
 await page.selectOption('#kind','uid');await page.fill('#owner','1001');await page.click('#apply');await page.waitForFunction(()=>document.querySelector('#status').textContent.includes('Saved snapshot'));
 await page.selectOption('#metric','apparent');await page.waitForFunction(()=>document.querySelector('#total-label').textContent.startsWith('apparent'));
 await page.reload();await page.waitForFunction(()=>document.querySelector('#status').textContent.includes('Saved snapshot'));
 await page.setViewportSize({width:390,height:844});await page.waitForTimeout(250);assert.equal(await page.evaluate(()=>document.documentElement.scrollWidth>innerWidth),false,'mobile horizontal overflow');
 const origin=new URL(url).origin,token=new URL(url).hash.slice(1);
 assert.equal((await fetch(origin+'/api/snapshots')).status,403);
 assert.equal((await fetch(origin+'/api/snapshots',{headers:{Authorization:'Bearer '+token,Origin:'https://example.com'}})).status,403);
 assert.deepEqual(errors,[]);assert.deepEqual(external,[]);assert.deepEqual(readFileSync(db),before);
 console.log('All eight lenses, navigation, filtering, mobile layout, offline assets, and source immutability passed.');
}catch(error){console.error(error);throw error;}finally{if(browser)await browser.close();if(server.exitCode===null){const ended=new Promise(resolve=>server.once('exit',resolve));server.kill('SIGINT');await ended;}rmSync(temp,{recursive:true,force:true});}
