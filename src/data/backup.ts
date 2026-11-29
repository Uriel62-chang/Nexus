import { type Doc } from './db'
export interface Backup { schemaVersion:1; documents:Doc[] }
const uuid=/^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i
export function validateBackup(input:unknown):Backup {
 if(!input || typeof input!=='object')throw Error('备份格式无效')
 const b=input as Record<string,unknown>;if(b.schemaVersion!==1||!Array.isArray(b.documents))throw Error('不支持的备份版本或文档格式')
 const ids=new Set<string>();const docs=b.documents as Doc[]
 for(const d of docs){if(!d || typeof d!=='object'||typeof d.id!=='string'||!uuid.test(d.id)||ids.has(d.id))throw Error('文档 ID 无效或重复');ids.add(d.id);if(typeof d.title!=='string'||!Array.isArray(d.body)||typeof d.text!=='string'||typeof d.favorite!=='boolean'||!Number.isSafeInteger(d.revision)||d.revision<0||!Number.isFinite(d.order)||typeof d.createdAt!=='string'||typeof d.updatedAt!=='string'||!(d.parentId===null||typeof d.parentId==='string')||!(d.deletedAt===null||typeof d.deletedAt==='string')||!(d.deletionBatch===null||(typeof d.deletionBatch==='string'&&uuid.test(d.deletionBatch)))||(d.deletedAt===null)!==(d.deletionBatch===null))throw Error('文档字段无效')}
 for(const d of docs){const seen=new Set([d.id]);let p=d.parentId;while(p){if(!ids.has(p)||seen.has(p))throw Error('父子关系无效或存在循环');seen.add(p);p=docs.find(x=>x.id===p)?.parentId??null}}
 return {schemaVersion:1,documents:docs}
}
