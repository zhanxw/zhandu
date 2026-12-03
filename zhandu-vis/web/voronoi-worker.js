importScripts('/vendor.js');
onmessage=({data:{tree,metric,width,height}})=>{
  try {
    const root=viz.hierarchy(tree).sum(d=>d.children?.length?0:d[metric]);
    viz.voronoiTreemap().clip([[0,0],[width,0],[width,height],[0,height]]).minWeightRatio(0.00001).maxIterationCount(60).convergenceRatio(0.02).prng(viz.randomLcg(42))(root);
    postMessage({cells:root.leaves().map(n=>({entry:n.data,polygon:n.polygon.map(p=>[p[0],p[1]])}))});
  }catch(error){postMessage({error:String(error)});}
};
