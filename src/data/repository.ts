import { isTauri, invoke } from '@tauri-apps/api/core'
import { db, init as webInit, save as webSave, move as webMove, trash as webTrash, restore as webRestore, seedDocuments, type Doc } from './db'
const native=isTauri()
const call=<T>(operation:string,payload:unknown={}):Promise<T>=>invoke('repository',{operation,payload})
export const desktop=native
export const location=()=>native?call<string>('location'):Promise.resolve('当前浏览器的 IndexedDB')
export async function init(){if(!native)return webInit();await call('init',{documents:seedDocuments()})}
export const listDocuments=():Promise<Doc[]>=>native?call('list'):db.documents.toArray()
export const getDocument=(id:string):Promise<Doc|undefined>=>native?call<Doc|null>('get',{id}).then(x=>x??undefined):db.documents.get(id)
export const addDocument=async(d:Doc)=>{if(native)await call('add',{doc:d});else await db.documents.add(d)}
export const updateDocument=async(id:string,changes:Partial<Doc>)=>{if(native)await call('update',{id,changes});else await db.documents.update(id,changes)}
export const getSetting=async(key:string):Promise<string|undefined>=>native?call<string|null>('get_setting',{key}).then(x=>x??undefined):(await db.settings.get(key))?.value
export const setSetting=async(key:string,value:string)=>{if(native)await call('set_setting',{key,value});else await db.settings.put({key,value})}
export const deleteSetting=async(key:string)=>{if(native)await call('delete_setting',{key});else await db.settings.delete(key)}
export const save=(id:string,revision:number,body:unknown[],text:string):Promise<Doc>=>native?call('save',{id,revision,body,text}):webSave(id,revision,body,text)
export const move=(id:string,parentId:string|null):Promise<void>=>native?call('move',{id,parentId}):webMove(id,parentId)
export const trash=(id:string):Promise<void>=>native?call('trash',{id}):webTrash(id)
export const restore=(id:string):Promise<void>=>native?call('restore',{id}):webRestore(id)

export async function replaceDocuments(documents:Doc[]){if(native){await call('replace_documents',{documents});return}await db.transaction('rw',db.documents,db.settings,async()=>{await db.documents.clear();await db.documents.bulkAdd(documents);await db.settings.delete('current');await db.settings.put({key:'initialized',value:'1'})})}
