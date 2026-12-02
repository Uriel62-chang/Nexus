import { describe, expect, it } from 'vitest'
import { buildGraphIndex, localIds, pageIds } from '../src/components/graphModel'
import type { Doc } from '../src/data/db'
const doc=(id:string,parentId:string|null=null,links:string[]=[],deletedAt:string|null=null):Doc=>({id,parentId,links,deletedAt,title:id,body:[],text:'',order:0,favorite:false,createdAt:'',updatedAt:'',deletionBatch:null,revision:0})
describe('graph data',()=>{
 it('groups hierarchy without inventing references and aggregates directed real links',()=>{const g=buildGraphIndex([doc('a'),doc('child','a',['grand','b','b','deleted']),doc('grand','child',['b']),doc('b'),doc('deleted',null,[],'deleted')]);expect(g.groups.map(x=>[x.id,x.count,x.internal])).toEqual([['a',3,1],['b',1,0]]);expect(g.groupEdges).toEqual([{source:'a',target:'b',count:2}]);expect(g.edges).toHaveLength(3);expect(localIds(g,'a',new Set())).toEqual(['a']);expect(new Set(localIds(g,'b',new Set()))).toEqual(new Set(['b','child','grand']))})
 it('handles missing or cyclic parents and preserves center when paginating',()=>{const g=buildGraphIndex([doc('a','b'),doc('b','a'),doc('c','missing')]);expect(g.groups.reduce((sum,x)=>sum+x.count,0)).toBe(3);expect(g.groupFor.get('a')).toBe(g.groupFor.get('b'));expect(pageIds(['a','b','c','d'],1,3,'a')).toEqual(['a','d']);expect(localIds(g,'missing',new Set())).toEqual([])})
})
