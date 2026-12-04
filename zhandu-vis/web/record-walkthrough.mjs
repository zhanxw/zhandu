// Real-time walkthrough. Only the opening command card is staged; all UI uses a disposable real scan.
import {chromium} from '@playwright/test';
import {spawn,execFileSync} from 'node:child_process';
import {mkdtempSync,mkdirSync,writeFileSync,utimesSync,rmSync} from 'node:fs';
import {tmpdir} from 'node:os';
import path from 'node:path';
import {fileURLToPath} from 'node:url';
const repo=path.resolve(path.dirname(fileURLToPath(import.meta.url)),'../..');
const out=path.resolve(process.argv[2]||'/tmp/zhandu-walkthrough');mkdirSync(out,{recursive:true});
const temp=mkdtempSync(path.join(tmpdir(),'zhandu-walkthrough-')),root=path.join(temp,'Example-project'),db=path.join(temp,'cache.sqlite');
for(const [i,dir] of ['Research','Datasets','Archives'].entries()){mkdirSync(path.join(root,dir),{recursive:true});for(let j=0;j<16;j++){const file=path.join(root,dir,`sample-${j}.bin`);writeFileSync(file,Buffer.alloc((i+1)*(j+1)*65536));const modified=new Date(Date.now()-(i*17+j)*30*86400000);utimesSync(file,modified,modified);}}
const scanner=process.env.SCAN_BINARY||path.join(repo,'target/debug/zhandu'),viewer=process.env.VIS_BINARY||path.join(repo,'zhandu-vis/target/debug/zhandu-vis');
let server,browser;
try{
 browser=await chromium.launch({headless:true,...(process.env.VIS_BROWSER?{executablePath:process.env.VIS_BROWSER}:{})});
 const context=await browser.newContext({viewport:{width:1440,height:1000},recordVideo:{dir:out,size:{width:1440,height:1000}}});const page=await context.newPage();
 await page.setContent('<body style="margin:0;padding:100px;background:#101717;color:#edf3ec;font:30px monospace"><h1>From a directory to a disk atlas</h1><p>Install the scanner and viewer together.</p><pre style="font-size:22px;white-space:pre-wrap;overflow-wrap:anywhere">curl -fsSL https://raw.githubusercontent.com/zhanxw/zhandu/main/zhandu-vis/install.sh | sh -s -- --with-scanner</pre><p>Then open your directory:</p><pre>zhandu-vis ~/Downloads</pre><p style="font:24px sans-serif;color:#b7ccb8">This demonstration uses a small synthetic Example-project directory.</p></body>');await page.waitForTimeout(9000);
 server=spawn(viewer,[root,'--database',db,'--scanner',scanner,'--no-open']);server.stderr.pipe(process.stderr);
 const url=await new Promise((resolve,reject)=>{let s='';server.stdout.on('data',c=>{s+=c;const m=s.match(/http:\/\/\S+/);if(m)resolve(m[0]);});server.on('error',reject);server.on('exit',c=>reject(Error('viewer exit '+c)));});
 await page.goto(url);await page.waitForFunction(()=>document.querySelector('#status').textContent.includes('Saved snapshot'),null,{timeout:30000});
 async function caption(text){await page.evaluate(text=>{let e=document.getElementById('demo-caption');if(!e){e=document.createElement('div');e.id='demo-caption';e.style.cssText='position:fixed;bottom:0;left:0;right:0;padding:22px 40px;background:#0a1212f5;border-top:1px solid #7ba78e;color:#edf5e8;font:23px/1.5 sans-serif;z-index:9999;pointer-events:none';document.body.append(e);}e.textContent=text;},text);}
 await caption('1 · A missing cache is created in the background. The page opens its saved results automatically.');await page.waitForTimeout(9000);
 await page.locator('.scan-panel').scrollIntoViewIfNeeded();await caption('2 · Last scan shows freshness. Auto refresh defaults to one hour. Scan now updates disk usage.');await page.waitForTimeout(9000);
 await page.click('#scan-details summary');await caption('3 · Expand Scan details and errors for scan status, the next scheduled scan, or Reload saved snapshot.');await page.waitForTimeout(9000);await page.click('#scan-details summary');
 await page.click('[data-lens="scatter"]');await page.locator('.workspace').scrollIntoViewIfNeeded();await caption('4 · Fossils & Dust plots file size against age. During import, previews cover only the files processed so far.');await page.waitForTimeout(9000);
 await page.click('#refresh-times');await caption('5 · Refresh timestamps rereads the displayed files’ ages. It does not rescan disk usage. Hover a point for its full path.');await page.waitForTimeout(9000);
 await page.click('#auto-rescan');await page.locator('.scan-panel').scrollIntoViewIfNeeded();await caption('6 · Pause scheduling prevents future automatic scans. A scan already running continues; Scan now still works.');await page.waitForTimeout(9000);await page.click('#auto-rescan');
 await page.click('#pause');await caption('7 · Pause graph updates freezes only the display. Background work continues. Resume to see the newest results.');await page.waitForTimeout(9000);
 await page.screenshot({path:path.join(repo,'docs/demo/zhandu-walkthrough.png')});
 const video=page.video();await context.close();const raw=await video.path();
 execFileSync('ffmpeg',['-y','-loglevel','error','-i',raw,'-vf','fps=25,format=yuv420p','-c:v','libx264','-crf','24','-movflags','+faststart',path.join(repo,'docs/demo/zhandu-walkthrough.mp4')]);
 console.log('Recorded real-time walkthrough (no speed-up).');
}finally{if(browser)await browser.close();if(server?.exitCode===null){const done=new Promise(r=>server.once('exit',r));server.kill('SIGINT');await done;}rmSync(temp,{recursive:true,force:true});}
