import { describe, expect, it } from 'vitest'
import { buildGraphIndex, localIds, pageIds } from '../src/components/graphModel'
import { clusterLayout, radialLayout } from '../src/components/graphLayout'
import { makeDoc, makeFolder, type Doc } from '../src/data/documentModel'
const doc=(id:string,parentId:string|null=null,links:string[]=[],deletedAt:string|null=null):Doc=>({id,parentId,links,deletedAt,title:id,body:[],text:'',order:0,favorite:false,createdAt:'',updatedAt:'',deletionBatch:null,revision:0})
describe('graph data',()=>{
 it('groups hierarchy without inventing references and aggregates directed real links',()=>{const g=buildGraphIndex([doc('a'),doc('child','a',['grand','b','b','deleted']),doc('grand','child',['b']),doc('b'),doc('deleted',null,[],'deleted')]);expect(g.groups.map(x=>[x.id,x.count,x.internal])).toEqual([['a',3,1],['b',1,0]]);expect(g.groupEdges).toEqual([{source:'a',target:'b',count:2}]);expect(g.edges).toHaveLength(3);expect(localIds(g,'a',new Set())).toEqual(['a']);expect(new Set(localIds(g,'b',new Set()))).toEqual(new Set(['b','child','grand']))})
 it('handles missing or cyclic parents and preserves center when paginating',()=>{const g=buildGraphIndex([doc('a','b'),doc('b','a'),doc('c','missing')]);expect(g.groups.reduce((sum,x)=>sum+x.count,0)).toBe(3);expect(g.groupFor.get('a')).toBe(g.groupFor.get('b'));expect(pageIds(['a','b','c','d'],1,3,'a')).toEqual(['a','d']);expect(localIds(g,'missing',new Set())).toEqual([])})
})

describe('graph layouts',()=>{
 it('lays out only actual connected components and remains deterministic',()=>{const nodes=['a','b','c','d'].map(id=>({id,degree:1})),edges=[{source:'a',target:'b',count:1},{source:'c',target:'d',count:1}];const points=clusterLayout(nodes,edges);expect(points.map(p=>p.id).sort()).toEqual(['a','b','c','d']);expect(clusterLayout(nodes,edges)).toEqual(points);const a=points.find(p=>p.id==='a')!,b=points.find(p=>p.id==='b')!,c=points.find(p=>p.id==='c')!;expect(Math.abs(a.x-b.x)).toBeLessThan(Math.abs(a.x-c.x));expect(radialLayout(nodes,edges,'a').find(p=>p.id==='a')).toEqual({id:'a',x:0,y:0})})
})

it('uses folders only for branch grouping and not as reference nodes',()=>{const folder=makeFolder('F'),a=makeDoc('A',folder.id),b=makeDoc('B',a.id);a.links=[b.id];const g=buildGraphIndex([folder,a,b]);expect(g.docs.map(d=>d.id)).toEqual([a.id,b.id]);expect(g.groups).toEqual([{id:folder.id,title:'F',count:2,internal:1}]);expect(g.edges).toEqual([{source:a.id,target:b.id,count:1}])})
