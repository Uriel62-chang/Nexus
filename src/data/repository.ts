import { validateBackup } from './backup'
import { seedLiterature, validLiterature, type Literature } from './literature'
import { isTauri, invoke } from '@tauri-apps/api/core'
import { db, init as webInit, save as webSave, move as webMove, relocate as webRelocate, type DropPlacement, trash as webTrash, restore as webRestore, restoreDocuments as webRestoreDocuments, purgeDocuments as webPurge, seedDocuments, isFolder, type Doc } from './db'
const native=isTauri()
const call=<T>(operation:string,payload:unknown={}):Promise<T>=>invoke('repository',{operation,payload})
export const desktop=native
export const chooseDataDirectory=(english:boolean)=>invoke<string|null>('choose_data_directory',{english})
export const moveDataDirectory=(directory:string)=>invoke<string>('move_data_directory',{directory})
export const finishDataMigration=(deleteOriginal:boolean)=>invoke<void>('finish_data_migration',{deleteOriginal})
export const location=()=>native?call<string>('location'):Promise.resolve('当前浏览器的 IndexedDB')
export async function init(){if(!native)return webInit();await call('init',{documents:seedDocuments()});const docs=await call<Doc[]>('list');await call('init_literature',{items:seedLiterature(docs.find(d=>d.title==='文献阅读笔记')?.id??null)});return false}
export const listDocuments=():Promise<Doc[]>=>native?call('list'):db.documents.toArray()
export const getDocument=(id:string):Promise<Doc|undefined>=>native?call<Doc|null>('get',{id}).then(x=>x??undefined):db.documents.get(id)
export const addDocument=async(d:Doc)=>{if(native)await call('add',{doc:d});else await db.transaction('rw',db.documents,async()=>{const docs=await db.documents.toArray();if(d.parentId&&!docs.some(p=>p.id===d.parentId&&!p.deletedAt))throw Error('父文档不存在或已删除');validateBackup({schemaVersion:2,documents:[...docs,d],literature:[]});await db.documents.add(d)})}
export const updateDocument=async(id:string,changes:Partial<Doc>,expectedTitle?:string)=>{if('kind' in changes)throw Error('不支持变更节点类型');if(native)await call('update',{id,changes,expectedTitle});else await db.transaction('rw',db.documents,async()=>{if(expectedTitle!==undefined){const current=await db.documents.get(id);if(!current||current.title!==expectedTitle)throw Error('标题版本冲突，请另存为副本')}const allowed:Partial<Doc>={};for(const key of ['title','favorite','updatedAt'] as const)if(changes[key]!==undefined)Object.assign(allowed,{[key]:changes[key]});if(!await db.documents.update(id,allowed))throw Error('文档不存在')})}
export const getSetting=async(key:string):Promise<string|undefined>=>native?call<string|null>('get_setting',{key}).then(x=>x??undefined):(await db.settings.get(key))?.value
export const setSetting=async(key:string,value:string)=>{if(native)await call('set_setting',{key,value});else await db.settings.put({key,value})}
export const deleteSetting=async(key:string)=>{if(native)await call('delete_setting',{key});else await db.settings.delete(key)}
export const save=(id:string,revision:number,body:unknown[],text:string):Promise<Doc>=>native?call('save',{id,revision,body,text}):webSave(id,revision,body,text)
export const move=(id:string,parentId:string|null):Promise<void>=>native?call('move',{id,parentId}):webMove(id,parentId)
export const relocate=(id:string,targetId:string,placement:DropPlacement):Promise<void>=>native?call('relocate',{id,targetId,placement}):webRelocate(id,targetId,placement)
export const trash=(id:string):Promise<void>=>native?call('trash',{id}):webTrash(id)
export const restore=(id:string):Promise<void>=>native?call('restore',{id}):webRestore(id)
export const restoreDocuments=(ids:string[]):Promise<void>=>native?call('restore_documents',{ids}):webRestoreDocuments(ids)
export const purgeDocuments=(ids:string[]):Promise<void>=>native?call('purge_documents',{ids}):webPurge(ids)

export const listLiterature=():Promise<Literature[]>=>native?call('list_literature'):db.literature.toArray()
export async function upsertLiterature(item:Literature){const ids=new Set((await listDocuments()).filter(d=>!isFolder(d)).map(d=>d.id));if(!validLiterature(item,ids))throw Error('文献字段无效');if(native)await call('upsert_literature',{item});else await db.literature.put(item)}
export async function deleteLiterature(id:string){if(native)await call('delete_literature',{id});else await db.literature.delete(id)}
export async function exportData():Promise<{documents:Doc[];literature:Literature[]}>{const data:{documents:Doc[];literature:Literature[]}=native?await call('export_data'):await db.transaction('r',db.documents,db.literature,async()=>({documents:await db.documents.toArray(),literature:await db.literature.toArray()}));validateBackup({schemaVersion:2,...data});return data}
export async function replaceDocuments(documents:Doc[],literature:Literature[]){validateBackup({schemaVersion:2,documents,literature});if(native){await call('replace_documents',{documents,literature});return}await db.transaction('rw',db.documents,db.settings,db.literature,async()=>{await db.documents.clear();await db.documents.bulkAdd(documents);await db.literature.clear();await db.literature.bulkAdd(literature);await db.settings.bulkDelete(['current','recent','backup.lastCompletedAt','backup.reminderSince']);await db.settings.bulkPut([{key:'initialized',value:'1'},{key:'literature_initialized',value:'1'}])})}

export const chooseDatabaseFile=(english:boolean)=>invoke<string|null>('choose_database_file',{english})
export const connectExistingDatabase=(path:string)=>invoke<string>('connect_existing_database',{path})
