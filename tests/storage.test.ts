import 'fake-indexeddb/auto'
import Dexie from 'dexie'
import { extractReferences } from '../src/data/references'
import { beforeEach, describe, expect, it } from 'vitest'
import { db, NexusDB, makeDoc, move, plainText, restore, save, seedDocuments, trash } from '../src/data/db'
beforeEach(async()=>{await db.documents.clear();await db.settings.clear()})
describe('document storage',()=>{
 it('rejects stale saves without overwriting the committed body',async()=>{const d=makeDoc('A');await db.documents.add(d);await save(d.id,0,[{content:[{text:'新内容'}]}],'新内容');await expect(save(d.id,0,[],'旧内容')).rejects.toThrow('版本冲突');expect((await db.documents.get(d.id))?.text).toBe('新内容')})
 it('rejects cycles and restores only the current deletion batch',async()=>{const a=makeDoc('A'),b=makeDoc('B',a.id),c=makeDoc('C',b.id);await db.documents.bulkAdd([a,b,c]);await expect(move(a.id,c.id)).rejects.toThrow();await trash(c.id);await trash(a.id);await restore(a.id);expect((await db.documents.get(a.id))?.deletedAt).toBeNull();expect((await db.documents.get(b.id))?.deletedAt).toBeNull();expect((await db.documents.get(c.id))?.deletedAt).not.toBeNull()})
 it('rebuilds derived text during the version 2 migration',async()=>{const name='migration-'+crypto.randomUUID();const old=new Dexie(name);old.version(1).stores({documents:'id,parentId,updatedAt,deletedAt',settings:'key'});const d=makeDoc('old');d.body=[{type:'paragraph',content:'示例正文'}];await old.table('documents').add(d);old.close();const next=new NexusDB(name);expect((await next.documents.get(d.id))?.text).toContain('示例正文');next.close();await Dexie.delete(name)})
 it('deduplicates nested references and removes them with the final occurrence',async()=>{const a=makeDoc('A'),b=makeDoc('B');await db.documents.bulkAdd([a,b]);const ref={type:'docRef',props:{targetId:b.id,label:'B'}};const body=[{type:'paragraph',content:[ref,ref],children:[{type:'paragraph',content:[ref]}]}];expect(extractReferences(body)).toEqual([b.id]);await save(a.id,0,body,'B');expect((await db.documents.get(a.id))?.links).toEqual([b.id]);await save(a.id,1,[{type:'paragraph',content:'none'}],'none');expect((await db.documents.get(a.id))?.links).toEqual([])})
 it('supports five levels and rejects moving an ancestor beneath its descendant',async()=>{const chain=[makeDoc('L1')];for(let i=1;i<5;i++)chain.push(makeDoc('L'+(i+1),chain[i-1].id));await db.documents.bulkAdd(chain);await expect(move(chain[0].id,chain[4].id)).rejects.toThrow();expect((await db.documents.get(chain[0].id))?.parentId).toBeNull()})
 it('rejects missing or trashed parents',async()=>{const a=makeDoc('A'),b=makeDoc('B');await db.documents.bulkAdd([a,b]);await expect(move(a.id,crypto.randomUUID())).rejects.toThrow();await trash(b.id);await expect(move(a.id,b.id)).rejects.toThrow();expect((await db.documents.get(a.id))?.parentId).toBeNull()})
 it('indexes text in seed blocks',()=>{expect(seedDocuments().find(d=>d.title==='路网拓扑与最短路径')?.text).toContain('Dijkstra')})
 it('extracts text recursively without indexing unrelated properties',()=>{expect(plainText([{content:[{text:'路网'}],children:[{content:[{text:'ABC'}]}],props:{url:'secret'}}])).toBe('路网 ABC')})
})
