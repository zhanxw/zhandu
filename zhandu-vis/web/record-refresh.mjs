// Real headless scan and automatic refresh, using disposable synthetic files.
import {chromium} from '@playwright/test';
import {spawn,spawnSync,execFileSync} from 'node:child_process';
import {mkdtempSync,mkdirSync,writeFileSync,truncateSync,rmSync} from 'node:fs';
import {tmpdir} from 'node:os';
import path from 'node:path';
import {fileURLToPath} from 'node:url';
const here=path.dirname(fileURLToPath(import.meta.url)),repo=path.resolve(here,'../..');
const out=path.resolve(process.argv[2]||'/tmp/zhandu-refresh-demo');mkdirSync(out,{recursive:true});
const temp=mkdtempSync(path.join(tmpdir(),'zhandu-refresh-demo-')),root=path.join(temp,'Example-project'),db=path.join(temp,'cache.sqlite');
const scanner=process.env.SCAN_BINARY||path.join(repo,'target/release/zhandu'),viewer=process.env.VIS_BINARY||path.join(repo,'zhandu-vis/target/release/zhandu-vis');
for(const [i,dir] of ['Research','Datasets','Archives'].entries()){mkdirSync(path.join(root,dir),{recursive:true});for(let j=0;j<12;j++){const f=path.join(root,dir,`sample-${j}.bin`);writeFileSync(f,Buffer.alloc((j+1)*4096));truncateSync(f,(i+1)*(j+1)*1024*1024);}}
const scanned=spawnSync(scanner,[root,'--scan-only','--no-journal','--cache-db',db],{encoding:'utf8'});if(scanned.status!==0)throw Error(scanned.stderr);
execFileSync('python3',['-c',"import sqlite3,sys; c=sqlite3.connect(sys.argv[1]); c.execute('UPDATE snapshots SET saved=saved-7200'); c.commit()",db]);
writeFileSync(path.join(root,'new-results.bin'),Buffer.alloc(8*1024*1024));
const server=spawn(viewer,['--database',db,'--scanner',scanner,'--no-open']);server.stderr.pipe(process.stderr);let browser;
try{
 const url=await new Promise((resolve,reject)=>{let s='';server.stdout.on('data',c=>{s+=c;const m=s.match(/http:\/\/\S+/);if(m)resolve(m[0]);});server.on('error',reject);});
 browser=await chromium.launch({headless:true,...(process.env.VIS_BROWSER?{executablePath:process.env.VIS_BROWSER}:{})});
 const context=await browser.newContext({viewport:{width:1280,height:800},recordVideo:{dir:out,size:{width:1280,height:800}}});
 const page=await context.newPage();
 await page.setContent('<body style="margin:0;padding:70px;background:#101717;color:#edf3ec;font:26px monospace"><h2>zhandu · Background scans</h2><pre id="command"></pre><p>One cache. Terminal and browser.</p></body>');
 await page.locator('#command').evaluate((e,text)=>e.textContent=text,'$ zhandu Example-project --scan-only\n\n'+scanned.stderr.trim()+'\n\n$ zhandu-vis\nAutomatic refresh after one hour.');
 await page.waitForTimeout(2200);
 await page.goto(url);await page.waitForFunction(()=>document.querySelector('#rows').textContent.includes('new-results.bin'),null,{timeout:25000});
 await page.evaluate(()=>{document.body.style.zoom='.8';window.scrollTo(0,100);});
 await page.waitForTimeout(900);
 await page.click('[data-lens="scatter"]');await page.waitForFunction(()=>document.querySelector('#status').textContent.includes('Saved snapshot'));
 await page.locator('#chart circle').first().dispatchEvent('mousemove',{clientX:650,clientY:460});await page.waitForTimeout(1600);
 await page.click('#auto-rescan');await page.waitForFunction(()=>document.querySelector('#auto-rescan').textContent.includes('Resume'));await page.waitForTimeout(1100);
 await page.click('#auto-rescan');await page.waitForFunction(()=>document.querySelector('#auto-rescan').textContent.includes('Pause'));await page.waitForTimeout(1100);
 await page.screenshot({path:path.join(out,'refresh.png')});
 const video=page.video();await context.close();
 const raw=await video.path(),duration=Number(execFileSync('ffprobe',['-v','error','-show_entries','format=duration','-of','csv=p=0',raw],{encoding:'utf8'}));
 const mp4=path.join(repo,'docs/demo/zhandu-refresh.mp4');
 execFileSync('ffmpeg',['-y','-loglevel','error','-i',raw,'-vf',`setpts=${14/duration}*PTS,fps=25,format=yuv420p`,'-t','14','-c:v','libx264','-crf','20','-movflags','+faststart',mp4]);
 execFileSync('ffmpeg',['-y','-loglevel','error','-i',mp4,'-filter_complex','fps=10,scale=960:-1,split[a][b];[a]palettegen=max_colors=128[p];[b][p]paletteuse=dither=bayer','-loop','0',path.join(repo,'docs/demo/zhandu-refresh.gif')]);
 console.log(mp4);
}finally{if(browser)await browser.close();if(server.exitCode===null){const done=new Promise(r=>server.once('exit',r));server.kill('SIGINT');await done;}rmSync(temp,{recursive:true,force:true});}
