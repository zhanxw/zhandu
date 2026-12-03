// Pure, bounded helpers shared by browser and unit tests.
export function hilbertXY(n, index) {
  let x=0,y=0,t=index;
  for(let s=1;s<n;s*=2){const rx=1&(t>>1),ry=1&(t^rx);if(ry===0){if(rx===1){x=s-1-x;y=s-1-y;}[x,y]=[y,x];}x+=s*rx;y+=s*ry;t=Math.floor(t/4);}
  return [x,y];
}
export function tileCounts(values, count) {
  const total=values.reduce((a,b)=>a+b,0);if(!total)return values.map(()=>0);
  const quotas=values.map(v=>v/total*count),result=quotas.map(Math.floor);
  let left=count-result.reduce((a,b)=>a+b,0);
  const order=quotas.map((q,i)=>[q-result[i],i]).sort((a,b)=>b[0]-a[0]||a[1]-b[1]);
  for(let i=0;i<left;i++)result[order[i][1]]++;
  return result;
}
export function boundedTree(node, metric, maxLeaves=40) {
  // Collapse small branches, preserving their exact total for weighted layouts.
  const copy={...node,children:[]};
  if(!node.children?.length || maxLeaves<2)return copy;
  const sorted=node.children.filter(c=>c[metric]>0).sort((a,b)=>b[metric]-a[metric]);
  const keep=sorted.slice(0,Math.min(Math.max(1,sorted.filter(c=>c[metric]>=node[metric]*0.001).length),maxLeaves-1));
  const rest=sorted.slice(keep.length);
  const spare=maxLeaves-keep.length-(rest.length?1:0);
  keep.forEach((c,i)=>copy.children.push(boundedTree(c,metric,1+(i===0?spare:0))));
  if(rest.length)copy.children.push({id:-1,name:'Other (layout limit)',directory:false,children:[],allocated:rest.reduce((a,c)=>a+c.allocated,0),apparent:rest.reduce((a,c)=>a+c.apparent,0),count:rest.reduce((a,c)=>a+c.count,0)});
  return copy;
}
