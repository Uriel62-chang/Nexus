import { extractReferences, validateReferenceNodes } from './references'
import { validLiterature, type Literature } from './literature'
import { repairDocumentRelations, stripOrphanedParent } from './repair'
import { validateBlocks } from './bodyValidation'
import { isFolder, type Doc } from './documentModel'
export interface Backup { schemaVersion:1|2; documents:Doc[]; literature:Literature[] }
const uuid=/^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i
export function validateBackup(input:unknown):Backup {
 if(!input || typeof input!=='object')throw Error('备份格式无效')
 const b=input as Record<string,unknown>;if((b.schemaVersion!==1&&b.schemaVersion!==2)||!Array.isArray(b.documents))throw Error('不支持的备份版本或文档格式')
 const docs=b.documents as Doc[],byId=new Map<string,Doc>()
 for(const d of docs){if(!d || typeof d!=='object'||!([undefined,'document','folder'].includes(d.kind))||(b.schemaVersion===1&&(d.kind==='folder'||!!d.orphanedParentId))||(d.orphanedParentId!=null&&(typeof d.orphanedParentId!=='string'||!uuid.test(d.orphanedParentId)||d.parentId!==null||d.deletedAt===null))||(isFolder(d)&&(!Array.isArray(d.body)||d.body.length!==0||d.text!==''))||typeof d.id!=='string'||!uuid.test(d.id)||byId.has(d.id))throw Error('文档 ID 无效或重复');byId.set(d.id,d);if(typeof d.title!=='string'||!Array.isArray(d.body)||typeof d.text!=='string'||typeof d.favorite!=='boolean'||!Number.isSafeInteger(d.revision)||d.revision<0||!Number.isFinite(d.order)||typeof d.createdAt!=='string'||Number.isNaN(Date.parse(d.createdAt))||typeof d.updatedAt!=='string'||Number.isNaN(Date.parse(d.updatedAt))||!(d.parentId===null||typeof d.parentId==='string')||!(d.deletedAt===null||(typeof d.deletedAt==='string'&&!Number.isNaN(Date.parse(d.deletedAt))))||!(d.deletionBatch===null||(typeof d.deletionBatch==='string'&&uuid.test(d.deletionBatch)))||(d.deletedAt===null)!==(d.deletionBatch===null))throw Error('文档字段无效');validateBlocks(d.body);validateReferenceNodes(d.body)}
 const visited=new Set<string>()
 for(const d of docs){if(!d.deletedAt&&d.parentId&&byId.get(d.parentId)?.deletedAt)throw Error('活跃文档的父节点已删除');const path=new Set<string>();let node:Doc|undefined=d;while(node&&!visited.has(node.id)){if(path.has(node.id))throw Error('父子关系存在循环');path.add(node.id);if(node.parentId){node=byId.get(node.parentId);if(!node)throw Error('父文档不存在')}else node=undefined}for(const id of path)visited.add(id)}
 for(const d of docs)for(const id of extractReferences(d.body))if(!byId.has(id)||isFolder(byId.get(id)!))throw Error('文档引用目标不存在')
 const literature=b.literature===undefined?[]:b.literature;if(!Array.isArray(literature))throw Error('文献数据无效');const ids=new Set<string>(),documentIds=new Set(docs.filter(d=>!isFolder(d)).map(d=>d.id));for(const item of literature){if(!validLiterature(item,documentIds)||ids.has(item.id))throw Error('文献字段或关联无效');ids.add(item.id)}
 return {schemaVersion:b.schemaVersion as 1|2,documents:docs,literature}
}
export function normalizeBackup(input:unknown):{backup:Backup;repairs:string[]} {
 if(!input||typeof input!=='object')return {backup:validateBackup(input),repairs:[]}
 const source=input as Record<string,unknown>,documents=source.documents
 if(!Array.isArray(documents)||!documents.every(item=>!!item&&typeof item==='object'))return {backup:validateBackup(input),repairs:[]}
 const repaired=repairDocumentRelations(documents as Doc[]),repairedDocuments=source.schemaVersion===1?repaired.documents.map(stripOrphanedParent):repaired.documents
 return {backup:validateBackup({...source,documents:repairedDocuments}),repairs:repaired.repairs}
}
