import {hilbertXY,tileCounts,boundedTree} from './layouts.js';
const d3=window.viz,$=id=>document.getElementById(id);
const token=location.hash.slice(1)||sessionStorage.getItem('zhandu-vis-token')||'';if(token)sessionStorage.setItem('zhandu-vis-token',token);history.replaceState(null,'',location.pathname);
const lenses=[
 ['treemap','Topography','Area represents space. Shading separates directory regions.'],
 ['sunburst','Astrolabe','Follow directory levels outward; click a segment to explore.'],
 ['icicle','Strata','Read the hierarchy from top to bottom. Width represents space.'],
 ['packing','Constellations','Nested circles reveal directory groups. Circle area represents space.'],
 ['voronoi','Cell Map','Weighted polygon areas approximate space. Limited to 40 regions.'],
 ['sankey','Storage River','Follow space from this directory into its children. Ribbon width represents bytes.'],
 ['scatter','Fossils & Dust','Large files by live modification age and saved size. Age does not imply disuse.'],
 ['hilbert','Block Tapestry','A space-filling curve maps large files into contiguous blocks; each tile represents equal bytes.']
];
const lensSubtitles={treemap:'Van Wijk 3D-Cushioned Treemap',sunburst:'Zoomable Radial Sunburst',icicle:'Icicle / Flame Cross-Section',packing:'Zoomable Circle Packing',voronoi:'Weighted Voronoi Treemap',sankey:'Alluvial / Sankey Flow Diagram',scatter:'Age × Size Log-Scatter Plot',hilbert:'Hilbert Space-Filling Curve'};
let lens='treemap',data=null,node=0,generation=0,worker=null,resizeTimer,paused=false,pending=null,activeMetadata=false,submissions=Promise.resolve(),loading=false,checking=false,replacing=false;
const observedSnapshots=new Map();let listedSnapshots=[];
const palette=['#86bf9e','#d9b56d','#74aeb8','#c18b79','#a79ac7','#9fc775','#d29db2','#77a6d1'];
const color=e=>e.id<0?'#52645e':palette[Math.abs(e.id)%palette.length];
const metric=()=>$('metric').value;
const size=n=>{if(!n)return '0 B';const i=Math.min(5,Math.floor(Math.log(n)/Math.log(1024)));return `${(n/1024**i).toLocaleString(undefined,{maximumFractionDigits:i?1:0})} ${['B','KiB','MiB','GiB','TiB','PiB'][i]}`;};
function status(text,error=false){$('status').textContent=text;$('status').classList.toggle('error',error);}
async function api(path,options={}){const r=await fetch('/api/'+path,{...options,headers:{Authorization:'Bearer '+token,'Content-Type':'application/json'}});const j=await r.json();if(!r.ok)throw Error(j.error||r.statusText);return j;}
const sleep=ms=>new Promise(r=>setTimeout(r,ms));
async function roots(snapshots=null){snapshots??=await api('snapshots');listedSnapshots=snapshots;for(const s of [...snapshots].reverse())observedSnapshots.set(s.scope_key,s.generation);const previous=$('snapshot').value;$('snapshot').replaceChildren();for(const s of snapshots){const o=new Option(`${s.root} · ${new Date(s.saved*1000).toLocaleString()}${s.interrupted?' · interrupted':s.errors?' · incomplete':''}`,s.id);$('snapshot').add(o);}if([...$('snapshot').options].some(o=>o.value===previous))$('snapshot').value=previous;$('setup').hidden=!!snapshots.length;for(const selector of ['.controls','.workspace','.details','#pause'])document.querySelector(selector).hidden=!snapshots.length;$('snapshot').disabled=!snapshots.length;$('refresh').disabled=!snapshots.length;if(!snapshots.length){status('Waiting for the first saved scan…');return false;}return true;}
async function load(refresh=false,refreshMetadata=false,background=false){const g=++generation;loading=true;replacing=background;pending=null;status(background?'Updated snapshot found · preparing replacement…':'Loading view…');if(!background)$('chart').style.opacity='.45';try {
 const request={directory_key:data&&node===data.tree.id?data.directory_key:null,preserve_path:refresh,snapshot:Number($('snapshot').value),node,kind:$('kind').value,owner:$('owner').value.trim(),metric:metric(),files:['scatter','hilbert'].includes(lens),metadata:lens==='scatter',refresh_metadata:refreshMetadata,refresh,top:$('scope').value==='top'};
 activeMetadata=request.metadata;
 // Serialize submissions so a late HTTP request cannot supersede a newer click.
 const submit=submissions.catch(()=>{}).then(()=>g===generation?api('view',{method:'POST',body:JSON.stringify(request)}):null);
 submissions=submit;
 const job=await submit;if(g!==generation||!job)return;
 let revision=-1;
 while(g===generation){const s=await api('result');if(g!==generation)return;if(s.id>job.id){throw Error('Another view replaced this request. Select Refresh to reload.');}if(s.id===job.id){
  status(paused?'Visual updates paused · background processing continues':s.progress+(s.metadata_progress?' · '+s.metadata_progress:''));
  if(s.preview && s.revision!==revision){revision=s.revision;if(!background||!s.preview.preview)present(s.preview);}
  if(s.result){activeMetadata=false;if(s.result.error)throw Error(s.result.error);present(s.result.data);if(!paused)status('Saved snapshot · read-only');
   if((lens==='scatter'&&!request.metadata&&!data?.timestamps_enabled)||(lens==='hilbert'&&!request.files&&!request.top)){load();}break;
  }
 }await sleep(250);}
 }catch(e){if(g===generation){status(e.message,true);if(background&&data)observedSnapshots.set(data.snapshot.scope_key,data.snapshot.generation);}}finally{if(g===generation){loading=false;replacing=false;$('chart').style.opacity='1';}}}
function navigate(id){if(id<0 || data?.preview)return;if(replacing){status('Preparing updated snapshot · directory navigation resumes when ready');return;}node=id;load();}
function timestampControl(enabled,priority=null){
 const g=generation;
 submissions=submissions.catch(()=>{}).then(()=>g===generation?api('metadata',{method:'POST',body:JSON.stringify({enabled,priority})}):null).catch(e=>{if(g===generation)status(e.message,true);});
}
function setLens(key){
 const previous=lens;lens=key;
 for(const b of $('lenses').children)b.setAttribute('aria-pressed',b.dataset.lens===key);
 if(replacing){
  render();activeMetadata=key==='scatter';timestampControl(key==='scatter');
 }else if(data?.preview){
  render();activeMetadata=key==='scatter';
  if(previous==='scatter'||key==='scatter')timestampControl(key==='scatter');
 }else if(activeMetadata&&key!=='scatter'){
  timestampControl(false);if(data)render();load();
 }else if(data&&!['scatter','hilbert'].includes(key)){render();}else{if(data)render();load();}
}
for(const [key,label] of lenses){const b=document.createElement('button');const name=document.createElement('span'),detail=document.createElement('small');name.textContent=label;detail.textContent=lensSubtitles[key];b.append(name,detail);b.dataset.lens=key;b.setAttribute('aria-pressed',key===lens);b.onclick=()=>setLens(key);$('lenses').append(b);}
$('refresh-times').onclick=()=>load(false,true);
$('scope').onchange=()=>load();
$('pause').onclick=()=>{paused=!paused;$('pause').textContent=paused?'Resume graph updates':'Pause graph updates';$('pause').setAttribute('aria-pressed',paused);if(!paused&&pending){data=pending;if(!data.preview)node=data.tree.id;pending=null;render();status(data.preview?'Preview · background processing continues':'Saved snapshot · read-only');}};
function present(value){if(paused){pending=value;return;}data=value;if(!value.preview)node=value.tree.id;$('chart').style.opacity='1';render();}
$('snapshot').onchange=()=>{node=0;load();};$('metric').onchange=()=>load();$('kind').onchange=()=>{$('owner-label').hidden=$('apply').hidden=$('kind').value==='all';$('owner').value='';updateOwners();if($('kind').value==='all')load();};$('apply').onclick=()=>load();$('owner').onkeydown=e=>{if(e.key==='Enter')load();};$('refresh').onclick=async()=>{try{await roots();await load(true,false,true);}catch(e){status(e.message,true);}};
function updateOwners(){if(!data)return;const list=$('kind').value==='gid'?data.groups:data.users;$('owners').replaceChildren(...list.map(o=>new Option(`${o.id} · ${size(o.bytes)}`,o.id)));}
function tooltip(event,e){const t=$('tooltip');t.textContent=`${e.path||e.name}\n${size(e[metric()])} · ${e.count.toLocaleString()} entries${e.directory?(data.preview?'\nNavigation available after indexing':'\nClick to explore'):''}${e.metadata_state==='unavailable'?'\nTimestamp unavailable':e.modified==null&&lens==='scatter'?'\nWaiting for timestamp':''}${e.modified!=null?'\nModified (live): '+new Date(e.modified*1000).toLocaleString():''}`;t.hidden=false;const box=t.getBoundingClientRect();t.style.left=Math.max(8,Math.min(event.clientX+12,innerWidth-box.width-8))+'px';t.style.top=Math.max(8,Math.min(event.clientY+12,innerHeight-box.height-8))+'px';}
function marks(selection,access=d=>d.data){selection.attr('class','mark').on('mousemove',(ev,d)=>tooltip(ev,access(d))).on('mouseleave',()=>$('tooltip').hidden=true).on('click',(_,d)=>{const e=access(d);if(e.directory)navigate(e.id);else if(lens==='scatter'&&e.modified==null&&e.metadata_state!=='unavailable'){timestampControl(true,e.id);status('Prioritized '+e.name+' · active filesystem calls finish first');}});selection.append('title').text(d=>`${access(d).path||access(d).name}: ${size(access(d)[metric()])}`);return selection;}
function render(){if(!data)return;$('refresh-times').hidden=lens!=='scatter';if(worker){worker.terminate();worker=null;}$('tooltip').hidden=true;const [,title,description]=lenses.find(l=>l[0]===lens);$('lens-title').textContent=title;$('lens-subtitle').textContent=lensSubtitles[lens];$('description').textContent=description;
 $('total').textContent=size(data.tree[metric()]);$('total-label').textContent=`${metric()} in ${data.top?'selected files':'this view'}`;
 $('snapshot-info').textContent=`Saved ${new Date(data.snapshot.saved*1000).toLocaleString()} · ${data.snapshot.interrupted?'INCOMPLETE: interrupted checkpoint':data.snapshot.errors?`INCOMPLETE: ${data.snapshot.errors} scan errors`:'Completed scan'} · Filter: ${data.filter.kind==='all'?'All owners':(data.filter.kind==='uid'?'User ':'Group ')+data.filter.owner} · Owner IDs are from the cache. Saved snapshots are checked every 5 seconds. Rescan filesystem updates disk usage; timestamps are refreshed separately.`;
 if(data.preview)$('snapshot-info').textContent+=` Preview · ${data.processed.toLocaleString()} entries processed · ${data.selection_complete?'largest-file selection complete; preparing full exploration':'largest files found so far; selection may change'}. Directory navigation becomes available when indexing finishes.`;
 $('breadcrumbs').replaceChildren();data.breadcrumbs.forEach((c,i)=>{if(i){const s=document.createElement('span');s.textContent='/';$('breadcrumbs').append(s);}const b=document.createElement('button');b.disabled=!!data.preview;b.textContent=c.name;b.onclick=()=>navigate(c.id);$('breadcrumbs').append(b);});updateOwners();
 const entries=['scatter','hilbert'].includes(lens)?data.files:(data.tree.children.length?data.tree.children:[data.tree]);
 $('rows').replaceChildren();for(const e of entries){const tr=document.createElement('tr');const name=document.createElement('td');const b=document.createElement(e.directory?'button':'span');b.textContent=(e.directory?'▸ ':'')+e.name;if(e.directory){b.disabled=!!data.preview;b.onclick=()=>navigate(e.id);}if(e.path)b.title=e.path;name.append(b);tr.append(name);for(const v of [size(e[metric()]),data.tree[metric()]?`${(e[metric()]/data.tree[metric()]*100).toFixed(1)}%`:'—',e.count.toLocaleString()]){const td=document.createElement('td');td.textContent=v;tr.append(td);}$('rows').append(tr);}
 const chart=$('chart');chart.replaceChildren();const W=Math.max(300,chart.clientWidth),H=chart.clientHeight;
 $('count').textContent=`${data.tree.count.toLocaleString()} entries`;
 $('coverage').textContent='Colors identify entries; size encodes space. Small entries and directory overhead are grouped as Other. Open a directory to reveal more detail.';
 if(data.top)$('coverage').textContent=topCoverage();
 if(!data.tree[metric()]){const p=document.createElement('div');p.className='empty';p.textContent='No bytes match this owner and size metric.';chart.append(p);return;}
 const svg=d3.select(chart).append('svg').attr('viewBox',`0 0 ${W} ${H}`).attr('role','img').attr('aria-label',title);
 const root=d3.hierarchy(data.tree,d=>(d.children||[]).filter(c=>c[metric()]>0)).sum(d=>d.children?.length?0:d[metric()]).sort((a,b)=>b.value-a.value);
 if(lens==='treemap'){
  d3.treemap().tile(d3.treemapSquarify).size([W,H]).paddingOuter(2).paddingInner(3).paddingTop(d=>d.children?18:0)(root);
  const defs=svg.append('defs');palette.concat('#52645e').forEach((c,i)=>{const g=defs.append('radialGradient').attr('id','cushion'+i);g.append('stop').attr('offset','0%').attr('stop-color',c);g.append('stop').attr('offset','100%').attr('stop-color',d3.color(c).darker(.65));});
  const nodes=svg.selectAll('g.cell').data(root.descendants().slice(1)).join('g').attr('transform',d=>`translate(${d.x0},${d.y0})`);
  marks(nodes.append('rect').attr('width',d=>Math.max(0,d.x1-d.x0)).attr('height',d=>Math.max(0,d.y1-d.y0)).attr('rx',2).attr('fill',d=>d.children?'#233831':`url(#cushion${d.data.id<0?8:Math.abs(d.data.id)%8})`));
  nodes.filter(d=>d.x1-d.x0>70&&d.y1-d.y0>16).append('text').attr('x',6).attr('y',13).text(d=>short(d.data.name,(d.x1-d.x0)/7));
 }else if(lens==='sunburst'){
  const R=Math.min(W,H)/2-8;d3.partition().size([2*Math.PI,R])(root);
  const g=svg.append('g').attr('transform',`translate(${W/2},${H/2})`);const arc=d3.arc().startAngle(d=>d.x0).endAngle(d=>d.x1).innerRadius(d=>d.y0).outerRadius(d=>d.y1-1).padAngle(.004);
  marks(g.selectAll('path').data(root.descendants().slice(1)).join('path').attr('d',arc).attr('fill',d=>color(d.data)));
  g.append('text').attr('text-anchor','middle').attr('y',0).text(size(root.value));
  g.append('text').attr('text-anchor','middle').attr('y',20).text('click to explore');
 }else if(lens==='icicle'){
  d3.partition().size([W,H])(root);const g=svg.selectAll('g').data(root.descendants()).join('g').attr('transform',d=>`translate(${d.x0},${d.y0})`);
  marks(g.append('rect').attr('width',d=>Math.max(0,d.x1-d.x0-2)).attr('height',d=>d.y1-d.y0-2).attr('fill',d=>color(d.data)));
  g.filter(d=>d.x1-d.x0>65).append('text').attr('x',8).attr('y',23).text(d=>short(d.data.name,(d.x1-d.x0)/7));
 }else if(lens==='packing'){
  d3.pack().size([W,H]).padding(4)(root);marks(svg.selectAll('circle').data(root.descendants()).join('circle').attr('cx',d=>d.x).attr('cy',d=>d.y).attr('r',d=>d.r).attr('fill',d=>d.children?'#22372e':color(d.data)).attr('stroke','#60746b'));
  svg.selectAll('text').data(root.leaves().filter(d=>d.r>34)).join('text').attr('x',d=>d.x).attr('y',d=>d.y).attr('text-anchor','middle').text(d=>short(d.data.name,d.r/4));
 }else if(lens==='voronoi'){
  $('coverage').textContent='Computing weighted Voronoi regions in a browser worker. At most 40 leaves; area is approximate, exact sizes are in the table.';
  worker=new Worker('/voronoi-worker.js');const thisWorker=worker;
  const timeout=setTimeout(()=>{if(worker===thisWorker){worker.terminate();worker=null;status('Voronoi layout timed out. Try opening a smaller directory.',true);}},8000);
  worker.onmessage=({data:result})=>{clearTimeout(timeout);if(worker!==thisWorker)return;worker.terminate();worker=null;if(result.error){status('Voronoi: '+result.error,true);return;}
   marks(svg.selectAll('path').data(result.cells).join('path').attr('d',d=>'M'+d.polygon.map(p=>p.join(',')).join('L')+'Z').attr('fill',d=>color(d.entry)).attr('stroke','#101717').attr('stroke-width',2),d=>d.entry);
   svg.selectAll('text').data(result.cells.filter(d=>Math.abs(d3.polygonArea(d.polygon))>5000)).join('text').attr('transform',d=>`translate(${d3.polygonCentroid(d.polygon)})`).attr('text-anchor','middle').text(d=>short(d.entry.name,18));$('coverage').textContent='Weighted Voronoi · up to 40 regions · approximate area; exact bytes remain in the table.'+(data.top?' '+topCoverage():'');
  };worker.onerror=()=>{clearTimeout(timeout);status('Voronoi worker failed; other lenses remain available.',true);};worker.postMessage({tree:boundedTree(data.tree,metric(),40),metric:metric(),width:W,height:H});
 }else if(lens==='sankey'){
  const flowRoot=d3.hierarchy(boundedTree(data.tree,metric(),40)).sum(d=>d.children?.length?0:d[metric()]);
  $('coverage').textContent='Up to 40 terminal flows; entries below 0.1% of their parent are grouped. Colors identify entries. Owner filters apply to every flow.'+(data.top?' '+topCoverage():'');
  const ns=flowRoot.descendants(),nodes=ns.map((n,i)=>({key:i,entry:n.data})),lookup=new Map(ns.map((n,i)=>[n,i]));const links=ns.slice(1).filter(n=>n.value>0).map(n=>({source:lookup.get(n.parent),target:lookup.get(n),value:n.value}));
  if(!links.length){svg.append('text').attr('x',20).attr('y',35).text('Open a directory with children to see flows.');return;}
  const graph=d3.sankey().nodeId(d=>d.key).nodeWidth(12).nodePadding(8).extent([[4,12],[W-4,H-12]])({nodes,links});
  svg.append('g').selectAll('path').data(graph.links).join('path').attr('d',d3.sankeyLinkHorizontal()).attr('fill','none').attr('stroke',d=>color(d.target.entry)).attr('stroke-opacity',.4).attr('stroke-width',d=>Math.max(.5,d.width));
  marks(svg.append('g').selectAll('rect').data(graph.nodes).join('rect').attr('x',d=>d.x0).attr('y',d=>d.y0).attr('width',d=>d.x1-d.x0).attr('height',d=>Math.max(1,d.y1-d.y0)).attr('fill',d=>color(d.entry)),d=>d.entry);
  svg.append('g').selectAll('text').data(graph.nodes.filter(n=>n.y1-n.y0>17)).join('text').attr('x',d=>d.x0<W/2?d.x1+6:d.x0-6).attr('y',d=>(d.y0+d.y1)/2+4).attr('text-anchor',d=>d.x0<W/2?'start':'end').text(d=>short(d.entry.name,22));
 }else if(lens==='scatter'){
  const files=data.files;
  if(!files.length){svg.append('text').attr('x',20).attr('y',40).text(data.preview?'Reading cached file sizes…':'No positive-size regular files in this view.');$('coverage').textContent=fileCoverage();return;}
  const points=files.filter(e=>e.modified!=null),now=Date.now()/1000;
  const pending=files.filter(e=>e.modified==null&&e.metadata_state!=='unavailable'),unavailable=files.filter(e=>e.metadata_state==='unavailable');
  const edge=W-105;
  const x=d3.scaleSymlog().domain([0,Math.max(1,d3.max(points,e=>Math.max(0,(now-e.modified)/86400))||1)]).range([85,edge]);
  const low=Math.max(1,d3.min(files,e=>e[metric()])||1),high=Math.max(low*1.1,d3.max(files,e=>e[metric()])||2);
  const y=d3.scaleLog().domain([low,high]).nice().range([H-55,35]);
  svg.append('rect').attr('x',edge+10).attr('y',20).attr('width',85).attr('height',H-75).attr('fill','#23302e');
  svg.append('text').attr('x',edge+52).attr('y',14).attr('text-anchor','middle').text('Age pending');
  svg.append('text').attr('x',edge+52).attr('y',28).attr('text-anchor','middle').style('font-size','10px').text('or unavailable');
  svg.append('g').attr('class','axis').attr('transform',`translate(0,${H-55})`).call(d3.axisBottom(x).ticks(4).tickFormat(d=>d.toLocaleString()));
  svg.append('g').attr('class','axis size-axis').attr('transform','translate(85,0)').call(d3.axisLeft(y).ticks(5,size));
  marks(svg.selectAll('circle').data(files).join('circle').attr('data-file-id',e=>e.id).attr('data-state',e=>e.modified!=null?'ready':e.metadata_state==='unavailable'?'unavailable':'pending').attr('cx',e=>e.modified!=null?x(Math.max(0,(now-e.modified)/86400)):edge+25+(Math.abs(e.id)%5)*13).attr('cy',e=>y(e[metric()])).attr('r',4).attr('fill',e=>e.modified!=null?color(e):e.metadata_state==='unavailable'?'#ffb0a1':'#a3b7b3').attr('opacity',.8),e=>e);
  svg.append('text').attr('x',(85+edge)/2).attr('y',H-10).attr('text-anchor','middle').text('Days since modification');
  $('coverage').textContent=`${points.length} ready · ${pending.length} pending · ${unavailable.length} unavailable. All ${files.length} cached file sizes are shown. Gray points await timestamps; pink points have unavailable ages. Click a pending point to prioritize it. The right-hand area has no age coordinate. Timestamps may be reused for 60 s; Refresh timestamps checks again. ${data.preview?'Import preview; timestamps load while indexing continues. ':''}${fileCoverage()}`;
 }else if(lens==='hilbert'){
  const entries=[...data.files].sort((a,b)=>a.name.localeCompare(b.name));const represented=entries.reduce((s,e)=>s+e[metric()],0),rest=Math.max(0,root.value-represented);
  if(rest)entries.push({id:-1,name:'Other files / directory overhead',allocated:metric()==='allocated'?rest:0,apparent:metric()==='apparent'?rest:0,count:0,directory:false});
  const counts=tileCounts(entries.map(e=>e[metric()]),4096),side=Math.min(W,H),cell=side/64,offset=(W-side)/2;let index=0;
  const shapes=entries.map((e,i)=>{let path='';for(let j=0;j<counts[i];j++){const[x,y]=hilbertXY(64,index++);path+=`M${offset+x*cell},${y*cell}h${cell+.1}v${cell+.1}h-${cell+.1}Z`;}return {entry:e,path};});
  marks(svg.selectAll('path').data(shapes).join('path').attr('d',d=>d.path).attr('fill',d=>color(d.entry)),d=>d.entry);
  $('coverage').textContent=`64 × 64 Hilbert grid · each tile ≈ ${size(root.value/4096)}. Files ordered by name; this does not represent physical disk locations. ${fileCoverage()}`;
 }
}
function topCoverage(){const percent=data.scope_bytes?100*data.tree[metric()]/data.scope_bytes:0;return `Largest ${data.files.length} files ${data.preview&&!data.selection_complete?'found so far ':''}represent ${percent.toFixed(1)}% of ${data.preview&&!data.selection_complete?'processed bytes':'scope bytes'}. Chart areas show selected files only; directory overhead and unselected files are excluded.`;}
function fileCoverage(){if(data.top)return topCoverage();const bytes=data.files.reduce((s,e)=>s+e[metric()],0);return `Largest ${data.files.length} files represent ${data.tree[metric()]?(100*bytes/data.tree[metric()]).toFixed(1):0}% of this view; selection capped at 512.`;}
function short(s,n){n=Math.max(4,Math.floor(n));return s.length>n?s.slice(0,n-1)+'…':s;}
window.addEventListener('resize',()=>{clearTimeout(resizeTimer);resizeTimer=setTimeout(render,150);});
function intervalLabel(seconds){if(seconds%86400===0)return seconds/86400+' days';if(seconds%3600===0)return seconds/3600+(seconds===3600?' hour':' hours');if(seconds%60===0)return seconds/60+' minutes';return seconds+' seconds';}
function relativeTime(saved){const seconds=Math.max(0,Date.now()/1000-saved);if(seconds<60)return 'just now';const minutes=Math.floor(seconds/60);if(minutes<60)return minutes+(minutes===1?' minute':' minutes')+' ago';const hours=Math.floor(minutes/60);return hours+(hours===1?' hour':' hours')+' ago';}
if(/Win/i.test(navigator.platform))$('setup-install').textContent="$env:ZHANDU_VIS_WITH_SCANNER='1'; irm https://raw.githubusercontent.com/zhanxw/zhandu/main/zhandu-vis/install.ps1 | iex";
async function checkUpdates(){
 if(checking)return;checking=true;
 try{
  const scan=await api('rescan');$('rescan').disabled=!scan.enabled||scan.running||!$('snapshot').value;
  $('rescan').title=scan.enabled?'Scan this saved root using zhandu --scan-only':'Rescans disabled by --no-auto-rescan';
  $('rescan').textContent=scan.running?'Scanning…':'Scan now';$('auto-rescan').hidden=!scan.automatic;$('auto-rescan').textContent=scan.paused?'Resume scheduling':'Pause scheduling';$('auto-rescan').dataset.paused=String(scan.paused);$('auto-rescan').setAttribute('aria-pressed',String(scan.paused));$('last-scan').textContent=scan.running?'Scan in progress':scan.last_completed?'Last scan: '+relativeTime(scan.last_completed):scan.initial_scan?'Preparing first scan':'Last scan: not available';
  $('auto-summary').textContent='Automatic refresh: '+(!scan.automatic?'off':scan.paused?'paused':'every '+intervalLabel(scan.interval_seconds));
  $('scan-status').textContent=[scan.last_completed?'Last completed: '+new Date(scan.last_completed*1000).toLocaleString():null,scan.next_due?'Next due: '+new Date(scan.next_due*1000).toLocaleString():null,scan.message].filter(Boolean).join(' · ');
  if(/failed|cannot|incomplete|incompatible|did not complete/i.test(scan.message||''))$('scan-details').open=true;
  if(!data&&scan.message)$('setup-message').textContent=scan.message;
  if(!data&&!loading&&!$('snapshot').value){if(await roots())await load();}
  if(!data&&!loading&&!paused){
   const previous=listedSnapshots.find(s=>String(s.id)===$('snapshot').value);
   if(previous){const snapshots=await api('snapshots');const next=snapshots.find(s=>s.scope_key===previous.scope_key);if(next&&next.generation!==previous.generation){await roots(snapshots);$('snapshot').value=String(next.id);await load(true,false,true);}}
  }
  if(data&&!replacing&&!paused&&(!loading||activeMetadata&&!data.preview)&&Number($('snapshot').value)===data.snapshot.id){
   const snapshots=await api('snapshots');
   const next=snapshots.find(s=>s.scope_key===data.snapshot.scope_key);
   if(next&&next.generation!==(observedSnapshots.get(next.scope_key)||data.snapshot.generation)){await roots(snapshots);$('snapshot').value=String(next.id);await load(true,false,true);}
  }
 }catch(e){$('scan-status').textContent=e.message;}finally{checking=false;}
}
$('auto-rescan').onclick=async()=>{try{await api('auto-rescan',{method:'POST',body:JSON.stringify({paused:$('auto-rescan').dataset.paused!=='true'})});await checkUpdates();}catch(e){$('scan-status').textContent=e.message;}};
$('rescan').onclick=async()=>{try{$('rescan').disabled=true;await api('rescan',{method:'POST',body:JSON.stringify({snapshot:Number($('snapshot').value)})});await checkUpdates();}catch(e){$('scan-status').textContent=e.message;$('rescan').disabled=false;}};
setInterval(checkUpdates,5000);
try{if(await roots())await load();await checkUpdates();}catch(e){status(e.message,true);}
