import {test} from 'node:test';
import assert from 'node:assert/strict';
import {hilbertXY,tileCounts,boundedTree} from './layouts.js';
test('Hilbert curve visits every tile exactly once with adjacent steps',()=>{
 for(const n of [2,4,64]){const points=Array.from({length:n*n},(_,i)=>hilbertXY(n,i));assert.equal(new Set(points.map(p=>p.join(','))).size,n*n);points.forEach(([x,y],i)=>{assert.ok(x>=0&&x<n&&y>=0&&y<n);if(i)assert.equal(Math.abs(x-points[i-1][0])+Math.abs(y-points[i-1][1]),1);});}
});
test('tile allocation conserves space at extreme size ratios',()=>{
 for(const values of [[1,1,1],[1e15,1,1],Array(512).fill(0).map((_,i)=>i+1)]){const counts=tileCounts(values,4096);assert.equal(counts.reduce((a,b)=>a+b,0),4096);assert.ok(counts.every(c=>Number.isInteger(c)&&c>=0));}
 assert.deepEqual(tileCounts([0,0],10),[0,0]);
});
test('Voronoi truncation preserves bytes and caps leaves',()=>{
 const children=Array.from({length:300},(_,i)=>({id:i,name:'entry'+i,allocated:i+1,apparent:2*(i+1),count:1,children:[]}));const tree={children,allocated:45150,apparent:90300};const bounded=boundedTree(tree,'allocated',40);assert.ok(bounded.children.length<=40);assert.equal(bounded.children.reduce((s,c)=>s+c.allocated,0),tree.allocated);
});
test('weighted layouts exclude zero-byte regions for the selected metric',()=>{
 const tree={allocated:10,apparent:100,children:[{id:1,allocated:10,apparent:10,children:[]},{id:2,allocated:0,apparent:90,children:[]}]};
 const bounded=boundedTree(tree,'allocated',40);assert.equal(bounded.children.length,1);assert.equal(bounded.children[0].allocated,10);
});
