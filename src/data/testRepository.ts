import { seedDocuments, isFolder, type Doc, type DropPlacement } from './documentModel'
import { seedLiterature, type Literature } from './literature'
import { extractReferences } from './references'

// This adapter is selected only by Vite's ui-shell mode. Its data is disposable
// and is intentionally separate from both the desktop database and legacy Web.
type State={documents:Doc[];literature:Literature[];settings:Record<string,string>}
const KEY='nexus-ui-shell-v1'
function seed():State{
 const source=seedDocuments(),ids=new Map(source.map((d,i)=>[d.id,`00000000-0000-4000-8000-${String(i+1).padStart(12,'0')}`]))
 let encoded=JSON.stringify(source);for(const [oldId,newId] of ids)encoded=encoded.split(oldId).join(newId)
 const documents=JSON.parse(encoded) as Doc[],note=documents.find(d=>d.title==='文献阅读笔记')?.id??null
 const literature=seedLiterature(note).map((item,i)=>({...item,id:`10000000-0000-4000-8000-${String(i+1).padStart(12,'0')}`}))
 return {documents,literature,settings:{initialized:'1',literature_initialized:'1','workspace.generation':'1'}}
}
function read():State{const raw=localStorage.getItem(KEY);if(raw)return JSON.parse(raw) as State;const data=seed();write(data);return data}
function write(data:State){localStorage.setItem(KEY,JSON.stringify(data))}
function copy<T>(value:T):T{return structuredClone(value)}
function requireDoc(data:State,id:string):Doc{const d=data.documents.find(x=>x.id===id);if(!d)throw Error('文档不存在');return d}
function checkGeneration(data:State,generation:number){if(Number(data.settings['workspace.generation']??1)!==generation)throw Error('工作区已在其他标签页恢复，请重新加载')}
function checkParent(data:State,id:string,parentId:string|null){const seen=new Set([id]);let parent=parentId;while(parent){if(seen.has(parent))throw Error('不能移动到自身或后代');seen.add(parent);const d=requireDoc(data,parent);if(d.deletedAt)throw Error('父文档不存在或已删除');parent=d.parentId}}
function descendants(data:State,id:string,batch?:string){const ids=new Set([id]);let changed=true;while(changed){changed=false;for(const d of data.documents)if(d.parentId&&ids.has(d.parentId)&&!ids.has(d.id)&&(!batch||d.deletionBatch===batch)){ids.add(d.id);changed=true}}return ids}
export function resetUiShell(){localStorage.removeItem(KEY);read()}
if(import.meta.env.MODE==='ui-shell')(window as unknown as {nexusUiShell:{reset:()=>void}}).nexusUiShell={reset:resetUiShell}
export const location=async()=>'浏览器 UI 测试数据（临时）'
export const init=async()=>{read();return false}
export const listDocuments=async():Promise<Doc[]>=>read().documents.map(d=>({...copy(d),body:[]}))
export const getDocument=async(id:string):Promise<Doc|undefined>=>copy(read().documents.find(d=>d.id===id))
export async function addDocument(d:Doc,generation=1){const data=read();checkGeneration(data,generation);checkParent(data,d.id,d.parentId);if(data.documents.some(item=>item.id===d.id))throw Error('文档已存在');data.documents.push(copy(d));write(data)}
export const addRecoveryCopy=addDocument
export async function updateDocument(id:string,changes:Partial<Doc>,expectedTitle?:string,generation=1){const data=read();checkGeneration(data,generation);const d=requireDoc(data,id);if(expectedTitle!==undefined&&d.title!==expectedTitle)throw Error('标题版本冲突，请另存为副本');for(const key of ['title','favorite','updatedAt'] as const)if(changes[key]!==undefined)Object.assign(d,{[key]:changes[key]});write(data)}
export const getSetting=async(key:string)=>read().settings[key]
export async function setSetting(key:string,value:string){const data=read();data.settings[key]=value;write(data)}
export async function deleteSetting(key:string){const data=read();delete data.settings[key];write(data)}
export async function save(id:string,revision:number,body:unknown[],text:string,generation:number):Promise<Doc>{const data=read();checkGeneration(data,generation);const d=requireDoc(data,id);if(d.deletedAt||isFolder(d))throw Error('文档不存在或已删除');if(d.revision!==revision)throw Error('版本冲突，请重新打开文档');Object.assign(d,{body:copy(body),text,links:extractReferences(body),revision:revision+1,updatedAt:new Date().toISOString()});write(data);return copy(d)}
export async function move(id:string,parentId:string|null,generation=1){const data=read();checkGeneration(data,generation);checkParent(data,id,parentId);Object.assign(requireDoc(data,id),{parentId,orphanedParentId:null,updatedAt:new Date().toISOString()});write(data)}
export async function relocate(id:string,targetId:string,placement:DropPlacement,generation=1){const data=read();checkGeneration(data,generation);const doc=requireDoc(data,id),target=requireDoc(data,targetId);if(id===targetId)throw Error('不能移动到自身或后代');const parentId=placement==='inside'?targetId:target.parentId;checkParent(data,id,parentId);const siblings=data.documents.filter(d=>!d.deletedAt&&d.parentId===parentId&&d.id!==id).sort((a,b)=>a.order-b.order);const index=placement==='inside'?siblings.length:siblings.findIndex(d=>d.id===targetId)+(placement==='after'?1:0);siblings.splice(index,0,doc);siblings.forEach((d,i)=>{d.order=i});doc.parentId=parentId;doc.orphanedParentId=null;write(data)}
export async function trash(id:string,generation=1){const data=read();checkGeneration(data,generation);const ids=descendants(data,id),batch=crypto.randomUUID(),time=new Date().toISOString();for(const d of data.documents)if(ids.has(d.id)&&!d.deletedAt){d.deletedAt=time;d.deletionBatch=batch}write(data)}
export async function restore(id:string,generation=1){const data=read();checkGeneration(data,generation);const root=requireDoc(data,id);if(!root.deletedAt||!root.deletionBatch)throw Error('只能恢复回收站中的文档');const ids=descendants(data,id,root.deletionBatch);if(root.parentId&&data.documents.some(d=>d.id===root.parentId&&d.deletedAt))root.parentId=null;for(const d of data.documents)if(ids.has(d.id)){d.deletedAt=null;d.deletionBatch=null;d.orphanedParentId=null}write(data)}
export async function restoreDocuments(ids:string[],generation=1){for(const id of ids)await restore(id,generation)}
export async function purgeDocuments(ids:string[],generation=1){const data=read();checkGeneration(data,generation);const batches=new Set(ids.map(id=>requireDoc(data,id).deletionBatch));const deleted=new Set(data.documents.filter(d=>d.deletedAt&&batches.has(d.deletionBatch)).map(d=>d.id));for(const d of data.documents)if(!deleted.has(d.id)&&extractReferences(d.body).some(id=>deleted.has(id)))throw Error('仍引用待删除的文档');for(const item of data.literature)if(item.noteId&&deleted.has(item.noteId))throw Error('仍关联待删除的文档');for(const d of data.documents)if(d.parentId&&deleted.has(d.parentId)&&!deleted.has(d.id)){d.orphanedParentId=d.parentId;d.parentId=null}data.documents=data.documents.filter(d=>!deleted.has(d.id));write(data)}
export const listLiterature=async()=>copy(read().literature)
export async function upsertLiterature(item:Literature,generation=1){const data=read();checkGeneration(data,generation);const index=data.literature.findIndex(x=>x.id===item.id);if(index<0)data.literature.push(copy(item));else data.literature[index]=copy(item);write(data)}
export async function deleteLiterature(id:string,generation=1){const data=read();checkGeneration(data,generation);data.literature=data.literature.filter(x=>x.id!==id);write(data)}
// Workspaces and snapshot semantics belong to native code, not this test shell.
const unsupported=()=>{throw Error('UI 测试壳不提供工作区备份或恢复')}
export async function exportData():Promise<{documents:Doc[];literature:Literature[]}>{return unsupported()}
export async function exportRawData():Promise<{documents:Doc[];literature:Literature[]}>{return unsupported()}
export async function exportRecoveryData():Promise<{documents:Doc[];literature:Literature[]}>{return unsupported()}
export async function initializeExistingWorkspace():Promise<void>{return unsupported()}
export async function replaceDocuments(_documents:Doc[],_literature:Literature[],_generation=1):Promise<number>{return unsupported()}
export async function getWorkspaceGeneration():Promise<number>{return Number(read().settings['workspace.generation']??1)}
