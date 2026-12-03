// Compose a 14-second terminal + browser introduction from real recordings.
import {chromium} from '@playwright/test';
import {execFileSync} from 'node:child_process';
import {readFileSync,mkdirSync} from 'node:fs';
import path from 'node:path';
import {fileURLToPath} from 'node:url';
const here=path.dirname(fileURLToPath(import.meta.url)),repo=path.resolve(here,'../..');
const recording=path.resolve(process.argv[2]||'/tmp/zhandu-vis-demo'),out=path.join(repo,'docs/demo');mkdirSync(out,{recursive:true});
const timing=JSON.parse(readFileSync(path.join(recording,'timing.json')));
const browser=await chromium.launch({headless:true,...(process.env.VIS_BROWSER?{executablePath:process.env.VIS_BROWSER}:{})});
try {
 const page=await browser.newPage({viewport:{width:1280,height:60}});
 for(const [file,title] of [['terminal','zhandu  ·  Scan and filter in the terminal'],['browser','zhandu-vis  ·  Eight lenses · Full paths · Automatic refresh.']]){
  await page.setContent(`<body style="margin:0;background:#101717;color:#eaf3e8;font:24px system-ui;display:flex;align-items:center;height:60px;padding-left:36px">${title}</body>`);
  await page.screenshot({path:path.join(recording,file+'.png')});
 }
}finally{await browser.close();}
const fit='scale=1280:740:force_original_aspect_ratio=decrease,pad=1280:800:(ow-iw)/2:60:color=0x101717,setsar=1,fps=25';
const recordedDuration=Number(execFileSync('ffprobe',['-v','error','-show_entries','format=duration','-of','default=noprint_wrappers=1:nokey=1',timing.video],{encoding:'utf8'}));
const trimStart=Math.max(0,recordedDuration-timing.duration);
const graph=`[0:v]trim=start=0:duration=2.5,setpts=PTS-STARTPTS,${fit}[t];[1:v]trim=start=${trimStart}:duration=${timing.duration},setpts=${11.5/timing.duration}*(PTS-STARTPTS),${fit},tpad=stop_mode=clone:stop_duration=2,trim=duration=11.5[b];[t][2:v]overlay=0:0:shortest=1[tt];[b][3:v]overlay=0:0:shortest=1[bb];[tt][bb]concat=n=2:v=1:a=0,format=yuv420p[v]`;
const mp4=path.join(out,'zhandu-intro.mp4');
execFileSync('ffmpeg',['-y','-hide_banner','-loglevel','error','-i',path.join(out,'zhandu-demo.mp4'),'-i',timing.video,'-loop','1','-i',path.join(recording,'terminal.png'),'-loop','1','-i',path.join(recording,'browser.png'),'-filter_complex',graph,'-map','[v]','-t','14','-c:v','libx264','-preset','slow','-crf','20','-movflags','+faststart',mp4],{stdio:'inherit'});
execFileSync('ffmpeg',['-y','-hide_banner','-loglevel','error','-i',mp4,'-filter_complex','fps=10,scale=960:-1:flags=lanczos,split[a][b];[a]palettegen=max_colors=128[p];[b][p]paletteuse=dither=bayer:bayer_scale=3','-loop','0',path.join(out,'zhandu-intro.gif')],{stdio:'inherit'});
console.log(mp4);
