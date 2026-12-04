import {chromium} from '@playwright/test';
import {spawn,spawnSync,execFileSync} from 'node:child_process';
import {mkdtempSync,mkdirSync,writeFileSync,existsSync,rmSync} from 'node:fs';
import {tmpdir} from 'node:os';
import path from 'node:path';
import assert from 'node:assert/strict';
import {fileURLToPath} from 'node:url';
const here=path.dirname(fileURLToPath(import.meta.url));
const temp=mkdtempSync(path.join(tmpdir(),'vis-first-')),root=path.join(temp,'example'),db=path.join(temp,'cache.sqlite');
mkdirSync(root);writeFileSync(path.join(root,'example.dat'),Buffer.alloc(8192));
const scanner=process.env.SCAN_BINARY||path.resolve(here,'../../target/debug/zhandu'),viewer=process.env.VIS_BINARY||path.resolve(here,'../target/debug/zhandu-vis');
let server,browser;
async function start(args){server=spawn(viewer,['--no-open','--database',db,...args]);return new Promise((resolve,reject)=>{let output='';server.stdout.on('data',c=>{output+=c;const m=output.match(/http:\/\/\S+/);if(m)resolve(m[0]);});server.on('error',reject);server.on('exit',code=>reject(Error('server exit '+code)));});}
async function stop(){if(server?.exitCode===null){const done=new Promise(r=>server.once('exit',r));server.kill('SIGINT');await done;}}
try{
 const invalid=spawnSync(viewer,[path.join(temp,'missing-directory'),'--database',db,'--no-open'],{encoding:'utf8'});assert.notEqual(invalid.status,0);assert.match(invalid.stderr,/Cannot open directory/);
 const file=spawnSync(viewer,[path.join(root,'example.dat'),'--database',db,'--no-open'],{encoding:'utf8'});assert.notEqual(file.status,0);assert.match(file.stderr,/PATH must be a directory/);
 browser=await chromium.launch({headless:true,...(process.env.VIS_BROWSER?{executablePath:process.env.VIS_BROWSER}:{})});const page=await browser.newPage(),errors=[];page.on('pageerror',e=>errors.push(e.message));
 await page.goto(await start([]));await page.locator('#setup').waitFor({state:'visible'});assert.equal(existsSync(db),false);assert.equal(await page.locator('.workspace').isVisible(),false);await stop();
 await page.goto(await start([root,'--no-auto-rescan']));await page.waitForFunction(()=>document.querySelector('#setup-message').textContent.includes('Omit --no-auto-rescan'));assert.equal(existsSync(db),false);await stop();
 await page.goto(await start([root,'--scanner',path.join(temp,'missing-scanner')]));await page.waitForFunction(()=>document.querySelector('#setup-message').textContent.includes('Cannot start'));assert.equal(await page.locator('#scan-details').getAttribute('open'),'');await stop();
 await page.goto(await start([root,'--scanner',scanner]));await page.waitForFunction(()=>document.querySelector('#rows').textContent.includes('example.dat'),null,{timeout:30000});assert.equal(await page.locator('#setup').isVisible(),false);assert.equal(await page.locator('#snapshot option').count(),1);
 await stop();
 const other=path.join(temp,'other');mkdirSync(other);writeFileSync(path.join(other,'other.dat'),'other');execFileSync(scanner,[other,'--scan-only','--no-journal','--cache-db',db]);
 await page.goto(await start([root,'--scanner',scanner]));await page.waitForFunction(()=>document.querySelector('#rows').textContent.includes('example.dat'),null,{timeout:30000});assert.equal(await page.locator('#snapshot option').count(),1);assert.ok(!(await page.locator('#snapshot').textContent()).includes('/other'));
 await page.click('[data-lens="scatter"]');await page.locator('.chart-heading #refresh-times').waitFor({state:'visible'});await page.click('#auto-rescan');await page.waitForFunction(()=>document.querySelector('#auto-rescan').textContent==='Resume scheduling');
 await page.setViewportSize({width:390,height:844});assert.ok(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth),'mobile overflow');assert.deepEqual(errors,[]);
 console.log('PASS: empty onboarding, disabled scans, missing scanner, first background scan, automatic display, lens controls, mobile');
}finally{if(browser)await browser.close();await stop();rmSync(temp,{recursive:true,force:true});}
