import { localizeError } from '../src/i18n'
import { describe, expect, it } from 'vitest'
import { makeDoc } from '../src/data/db'
import { newLiterature } from '../src/data/literature'
import { validateBackup } from '../src/data/backup'
describe('backup validation',()=>{
 it('accepts inline math and rejects malformed inline math',()=>{const d=makeDoc('A');d.body=[{type:'paragraph',content:[{type:'inlineMath',props:{latex:'q_{m}'}}]}];expect(validateBackup({schemaVersion:1,documents:[d]}).documents).toHaveLength(1);d.body=[{type:'paragraph',content:[{type:'inlineMath',props:{latex:2}}]}];expect(()=>validateBackup({schemaVersion:1,documents:[d]})).toThrow()})
 it('rejects unknown versions and duplicate IDs',()=>{const d=makeDoc('A');expect(()=>validateBackup({schemaVersion:2,documents:[d]})).toThrow();expect(()=>validateBackup({schemaVersion:1,documents:[d,d]})).toThrow()})
 it('validates literature IDs, fields and note references',()=>{const d=makeDoc('A');const item={...newLiterature(),title:'Paper',noteId:d.id};expect(validateBackup({schemaVersion:1,documents:[d],literature:[item]}).literature).toHaveLength(1);expect(()=>validateBackup({schemaVersion:1,documents:[d],literature:[item,item]})).toThrow();expect(()=>validateBackup({schemaVersion:1,documents:[d],literature:[{...item,noteId:crypto.randomUUID()}]})).toThrow()})
 it('rejects malformed or missing document reference targets',()=>{const d=makeDoc('A');d.body=[{type:'paragraph',content:[{type:'docRef',props:{targetId:'bad',label:'x'}}]}];expect(()=>validateBackup({schemaVersion:1,documents:[d]})).toThrow();d.body=[{type:'paragraph',content:[{type:'docRef',props:{targetId:crypto.randomUUID(),label:'x'}}]}];expect(()=>validateBackup({schemaVersion:1,documents:[d]})).toThrow()})
 it('accepts default divider and toggle blocks but rejects malformed tables',()=>{const d=makeDoc('A');d.body=[{type:'divider'},{type:'toggleListItem',content:'可折叠'}];expect(validateBackup({schemaVersion:1,documents:[d]}).documents).toHaveLength(1);d.body=[{type:'table',content:{type:'tableContent'}}];expect(()=>validateBackup({schemaVersion:1,documents:[d]})).toThrow()})
 it('rejects malformed blocks and dates before replacing any data',()=>{const d=makeDoc('A');d.body=[null];expect(()=>validateBackup({schemaVersion:1,documents:[d]})).toThrow();d.body=[];d.createdAt='not-a-date';expect(()=>validateBackup({schemaVersion:1,documents:[d]})).toThrow()})
 it('rejects missing parents and cycles',()=>{const a=makeDoc('A'),b=makeDoc('B',a.id);a.parentId=b.id;expect(()=>validateBackup({schemaVersion:1,documents:[a,b]})).toThrow();a.parentId=crypto.randomUUID();expect(()=>validateBackup({schemaVersion:1,documents:[a]})).toThrow()})
})

describe('localized errors',()=>{it('translates longer storage errors without partially replacing them',()=>{expect(localizeError('en',Error('文档不存在或已删除'))).toBe('Error: Document does not exist or has been deleted');expect(localizeError('en',Error('父文档不存在或已删除'))).toBe('Error: Parent document does not exist or has been deleted');expect(localizeError('zh',Error('备份格式无效'))).toContain('备份格式无效')})})
