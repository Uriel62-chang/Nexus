import { describe, expect, it } from 'vitest'
import { makeDoc } from '../src/data/db'
import { validateBackup } from '../src/data/backup'
describe('backup validation',()=>{
 it('rejects unknown versions and duplicate IDs',()=>{const d=makeDoc('A');expect(()=>validateBackup({schemaVersion:2,documents:[d]})).toThrow();expect(()=>validateBackup({schemaVersion:1,documents:[d,d]})).toThrow()})
 it('rejects missing parents and cycles',()=>{const a=makeDoc('A'),b=makeDoc('B',a.id);a.parentId=b.id;expect(()=>validateBackup({schemaVersion:1,documents:[a,b]})).toThrow();a.parentId=crypto.randomUUID();expect(()=>validateBackup({schemaVersion:1,documents:[a]})).toThrow()})
})
