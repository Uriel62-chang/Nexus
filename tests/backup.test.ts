import { localizeError } from '../src/i18n'
import { describe, expect, it } from 'vitest'
import { makeDoc, makeFolder } from '../src/data/documentModel'
import { newLiterature } from '../src/data/literature'
import { normalizeBackup, validateBackup } from '../src/data/backup'
describe('backup validation',()=>{
 it('accepts inline math and rejects malformed inline math',()=>{const d=makeDoc('A');d.body=[{type:'paragraph',content:[{type:'inlineMath',props:{latex:'q_{m}'}}]}];expect(validateBackup({schemaVersion:1,documents:[d]}).documents).toHaveLength(1);d.body=[{type:'paragraph',content:[{type:'inlineMath',props:{latex:2}}]}];expect(()=>validateBackup({schemaVersion:1,documents:[d]})).toThrow()})
 it('rejects unknown versions and duplicate IDs',()=>{const d=makeDoc('A');expect(()=>validateBackup({schemaVersion:3,documents:[d]})).toThrow();expect(()=>validateBackup({schemaVersion:1,documents:[d,d]})).toThrow()})
 it('validates literature IDs, fields and note references',()=>{const d=makeDoc('A');const item={...newLiterature(),title:'Paper',noteId:d.id};expect(validateBackup({schemaVersion:1,documents:[d],literature:[item]}).literature).toHaveLength(1);expect(()=>validateBackup({schemaVersion:1,documents:[d],literature:[item,item]})).toThrow();expect(()=>validateBackup({schemaVersion:1,documents:[d],literature:[{...item,noteId:crypto.randomUUID()}]})).toThrow()})
 it('rejects malformed or missing document reference targets',()=>{const d=makeDoc('A');d.body=[{type:'paragraph',content:[{type:'docRef',props:{targetId:'bad',label:'x'}}]}];expect(()=>validateBackup({schemaVersion:1,documents:[d]})).toThrow();d.body=[{type:'paragraph',content:[{type:'docRef',props:{targetId:crypto.randomUUID(),label:'x'}}]}];expect(()=>validateBackup({schemaVersion:1,documents:[d]})).toThrow()})
 it('accepts default divider and toggle blocks but rejects malformed tables',()=>{const d=makeDoc('A');d.body=[{type:'divider'},{type:'toggleListItem',content:'可折叠'}];expect(validateBackup({schemaVersion:1,documents:[d]}).documents).toHaveLength(1);d.body=[{type:'table',content:{type:'tableContent'}}];expect(()=>validateBackup({schemaVersion:1,documents:[d]})).toThrow()})
 it('rejects malformed blocks and dates before replacing any data',()=>{const d=makeDoc('A');d.body=[null];expect(()=>validateBackup({schemaVersion:1,documents:[d]})).toThrow();d.body=[];d.createdAt='not-a-date';expect(()=>validateBackup({schemaVersion:1,documents:[d]})).toThrow()})
 it('rejects missing parents and cycles',()=>{const a=makeDoc('A'),b=makeDoc('B',a.id);a.parentId=b.id;expect(()=>validateBackup({schemaVersion:1,documents:[a,b]})).toThrow();a.parentId=crypto.randomUUID();expect(()=>validateBackup({schemaVersion:1,documents:[a]})).toThrow()})
})

describe('localized errors',()=>{it('translates longer storage errors without partially replacing them',()=>{expect(localizeError('en',Error('文档不存在或已删除'))).toBe('Error: Document does not exist or has been deleted');expect(localizeError('en',Error('父文档不存在或已删除'))).toBe('Error: Parent document does not exist or has been deleted');expect(localizeError('zh',Error('备份格式无效'))).toContain('备份格式无效')})})

describe('folder backup compatibility',()=>{
 it('round trips mixed trees and accepts legacy documents while excluding invalid folder targets',()=>{const root=makeFolder('root'),doc=makeDoc('child',root.id),folder=makeFolder('nested',doc.id),legacy=makeDoc('legacy');delete legacy.kind;expect(validateBackup({schemaVersion:1,documents:[legacy]}).documents[0]).toEqual(legacy);const data={schemaVersion:2,documents:[root,doc,folder,legacy],literature:[]};expect(validateBackup(JSON.parse(JSON.stringify(data))).documents).toEqual(data.documents);expect(()=>validateBackup({...data,schemaVersion:1})).toThrow();expect(()=>validateBackup({...data,documents:[{...root,body:[{type:'paragraph',content:'data'}]},doc,folder,legacy]})).toThrow();doc.body=[{type:'paragraph',content:[{type:'docRef',props:{targetId:root.id,label:'root'}}]}];expect(()=>validateBackup(data)).toThrow('引用目标');doc.body=[];expect(()=>validateBackup({...data,literature:[{...newLiterature(),title:'paper',noteId:root.id}]})).toThrow()})
})

it('rejects active orphan markers and live children of deleted parents',()=>{
 const parent=makeFolder('deleted'),child=makeDoc('child',parent.id);parent.deletedAt=new Date().toISOString();parent.deletionBatch=crypto.randomUUID()
 expect(()=>validateBackup({schemaVersion:2,documents:[parent,child]})).toThrow('父节点已删除')
 child.parentId=null;child.orphanedParentId=parent.id
 expect(()=>validateBackup({schemaVersion:2,documents:[parent,child]})).toThrow()
 child.deletedAt=parent.deletedAt;child.deletionBatch=crypto.randomUUID()
 expect(()=>validateBackup({schemaVersion:2,documents:[parent,child]})).not.toThrow()
})
it('normalizes old relationship anomalies before enforcing the strict backup rules',()=>{
 const parent=makeFolder('deleted'),child=makeDoc('child',parent.id),orphan=makeDoc('orphan');parent.deletedAt=new Date().toISOString();parent.deletionBatch=crypto.randomUUID();orphan.orphanedParentId=crypto.randomUUID()
 const normalized=normalizeBackup({schemaVersion:2,documents:[parent,child,orphan],literature:[]})
 expect(normalized.repairs).toHaveLength(2);expect(normalized.backup.documents.find(doc=>doc.id===child.id)?.parentId).toBeNull();expect(normalized.backup.documents.find(doc=>doc.id===orphan.id)?.orphanedParentId).toBeNull()
})
it('repairs deleted documents whose parent no longer exists',()=>{
 const missing=crypto.randomUUID(),deleted=makeDoc('deleted');deleted.parentId=missing;deleted.deletedAt=new Date().toISOString();deleted.deletionBatch=crypto.randomUUID()
 const normalized=normalizeBackup({schemaVersion:2,documents:[deleted],literature:[]})
 expect(normalized.repairs).toHaveLength(1);expect(normalized.backup.documents[0].parentId).toBeNull();expect(normalized.backup.documents[0].orphanedParentId).toBe(missing)
 expect(normalizeBackup({schemaVersion:1,documents:[deleted],literature:[]}).backup.documents[0]).not.toHaveProperty('orphanedParentId')
})
