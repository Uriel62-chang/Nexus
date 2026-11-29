import 'fake-indexeddb/auto'
import { beforeEach, describe, expect, it } from 'vitest'
import { db, makeDoc, move, plainText, restore, save, trash } from '../src/data/db'
beforeEach(async()=>{await db.documents.clear();await db.settings.clear()})
describe('document storage',()=>{
 it('rejects stale saves without overwriting the committed body',async()=>{const d=makeDoc('A');await db.documents.add(d);await save(d.id,0,[{content:[{text:'新内容'}]}],'新内容');await expect(save(d.id,0,[],'旧内容')).rejects.toThrow('版本冲突');expect((await db.documents.get(d.id))?.text).toBe('新内容')})
 it('rejects cycles and restores only the current deletion batch',async()=>{const a=makeDoc('A'),b=makeDoc('B',a.id),c=makeDoc('C',b.id);await db.documents.bulkAdd([a,b,c]);await expect(move(a.id,c.id)).rejects.toThrow();await trash(c.id);await trash(a.id);await restore(a.id);expect((await db.documents.get(a.id))?.deletedAt).toBeNull();expect((await db.documents.get(b.id))?.deletedAt).toBeNull();expect((await db.documents.get(c.id))?.deletedAt).not.toBeNull()})
 it('extracts text recursively without indexing unrelated properties',()=>{expect(plainText([{content:[{text:'路网'}],children:[{content:[{text:'ABC'}]}],props:{url:'secret'}}])).toBe('路网 ABC')})
})
