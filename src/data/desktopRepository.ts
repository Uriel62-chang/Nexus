import { invoke } from '@tauri-apps/api/core'
import { seedLiterature, type Literature } from './literature'
import { seedDocuments, type Doc, type DropPlacement } from './documentModel'
import { validateBackup } from './backup'
import { repairDocumentRelations } from './repair'
import { extractReferences } from './references'
import type { HistoryMeta, HistoryPreview, HistoryReason, HistoryRestoreResult } from './historyModel'
const call=<T>(operation:string,payload:unknown={}):Promise<T>=>invoke('repository',{operation,payload})
export const location=()=>call<string>('location')
export async function init(){await call('init',{documents:seedDocuments()});const docs=await call<Doc[]>('list');await call('init_literature',{items:seedLiterature(docs.find(d=>d.title==='文献阅读笔记')?.id??null)});return false}
export const listDocuments=():Promise<Doc[]>=>call('list')
export const getDocument=(id:string):Promise<Doc|undefined>=>call<Doc|null>('get',{id}).then(x=>x??undefined)
export const addDocument=async(doc:Doc,generation:number=1)=>{await call('add',{doc,generation})}
export const addRecoveryCopy=async(doc:Doc,generation:number=1)=>{await call('add_recovery',{doc,generation})}
export const updateDocument=async(id:string,changes:Partial<Doc>,expectedTitle?:string,generation?:number)=>{if('kind' in changes)throw Error('不支持变更节点类型');await call('update',{id,changes,expectedTitle,generation})}
export const getSetting=(key:string):Promise<string|undefined>=>call<string|null>('get_setting',{key}).then(x=>x??undefined)
export const setSetting=async(key:string,value:string,generation:number)=>{await call('set_setting',{key,value,generation})}
export const deleteSetting=async(key:string,generation:number)=>{await call('delete_setting',{key,generation})}
export const save=(id:string,revision:number,body:unknown[],text:string,generation:number):Promise<Doc>=>call('save',{id,revision,body,text,generation})
export const move=(id:string,parentId:string|null,generation:number=1):Promise<void>=>call('move',{id,parentId,generation})
export const relocate=(id:string,targetId:string,placement:DropPlacement,generation:number=1):Promise<void>=>call('relocate',{id,targetId,placement,generation})
export const trash=(id:string,generation:number=1):Promise<void>=>call('trash',{id,generation})
export const trashMany=(ids:string[],generation:number=1):Promise<void>=>call('trash_many',{ids,generation})
export const moveMany=(ids:string[],parentId:string|null,generation:number=1):Promise<void>=>call('move_many',{ids,parentId,generation})
export const restore=(id:string,generation:number=1):Promise<void>=>call('restore',{id,generation})
export const restoreDocuments=(ids:string[],generation:number=1):Promise<void>=>call('restore_documents',{ids,generation})
export const purgeDocuments=(ids:string[],generation:number=1):Promise<void>=>call('purge_documents',{ids,generation})
export const listLiterature=():Promise<Literature[]>=>call('list_literature')
export const upsertLiterature=async(item:Literature,generation:number=1)=>{await call('upsert_literature',{item,generation})}
export const deleteLiterature=async(id:string,generation:number=1)=>{await call('delete_literature',{id,generation})}
export async function exportRawData():Promise<{documents:Doc[];literature:Literature[]}>{return call('export_data')}
export async function exportData(){const data=await exportRawData(),normalized={documents:repairDocumentRelations(data.documents).documents,literature:data.literature};validateBackup({schemaVersion:2,...normalized});return normalized}
export const exportRecoveryData=exportRawData
export async function initializeExistingWorkspace(){await call('initialize_existing')}
export async function replaceDocuments(documents:Doc[],literature:Literature[],expectedGeneration:number=1):Promise<number>{const repaired=repairDocumentRelations(documents).documents.map(doc=>({...doc,links:extractReferences(doc.body)}));validateBackup({schemaVersion:2,documents:repaired,literature});return call('replace_documents',{documents:repaired,literature,generation:expectedGeneration})}
export async function getWorkspaceGeneration():Promise<number>{const value=await call<number|string|null>('workspace_generation'),generation=Number(value??1);return Number.isSafeInteger(generation)&&generation>0?generation:1}
export const listHistory=(documentId:string,generation=1):Promise<HistoryMeta[]>=>call('history_list',{documentId,generation})
export const previewHistory=(documentId:string,id:string,generation=1):Promise<HistoryPreview|undefined>=>call<HistoryPreview|null>('history_preview',{documentId,id,generation}).then(value=>value??undefined)
export const recordHistory=(documentId:string,reason:HistoryReason,generation=1):Promise<boolean>=>call('history_record',{documentId,reason,generation})
export const restoreHistory=(documentId:string,id:string,revision:number,title:string,generation=1):Promise<HistoryRestoreResult>=>call('history_restore',{documentId,id,revision,title,generation})
