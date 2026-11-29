import { seedLiterature, type Literature } from './literature'
import Dexie, { type EntityTable } from 'dexie'

export interface Doc { id:string; parentId:string|null; title:string; body:unknown[]; text:string; order:number; favorite:boolean; createdAt:string; updatedAt:string; deletedAt:string|null; deletionBatch:string|null; revision:number }
export interface Setting { key:string; value:string }
export class NexusDB extends Dexie {
  documents!:EntityTable<Doc,'id'>
  settings!:EntityTable<Setting,'key'>
  literature!:EntityTable<Literature,'id'>
  constructor(name='nexus-web') { super(name); this.version(1).stores({documents:'id,parentId,updatedAt,deletedAt',settings:'key'}); this.version(2).stores({documents:'id,parentId,updatedAt,deletedAt',settings:'key'}).upgrade(tx=>tx.table<Doc>('documents').toCollection().modify(d=>{d.text=plainText(d.body)})); this.version(3).stores({documents:'id,parentId,updatedAt,deletedAt',settings:'key',literature:'id,year,status,noteId'}) }
}
export const db = new NexusDB()
const now=()=>new Date().toISOString()
export function makeDoc(title:string,parentId:string|null=null):Doc { const time=now(); return {id:crypto.randomUUID(),parentId,title,body:[],text:'',order:Date.now(),favorite:false,createdAt:time,updatedAt:time,deletedAt:null,deletionBatch:null,revision:0} }
export function seedDocuments():Doc[] {
 const welcome=makeDoc('欢迎使用 Nexus');welcome.body=[{type:'heading',props:{level:2},content:'开始使用'},{type:'paragraph',content:'使用 / 插入内容块，按 Ctrl+K 搜索。编辑后自动保存，请定期在设置中导出备份。你的数据保存在本地。'}]
 const traffic=makeDoc('交通工程'),road=makeDoc('路网拓扑与最短路径',traffic.id),flow=makeDoc('交通流理论',traffic.id),research=makeDoc('科研工作'),reading=makeDoc('文献阅读笔记',research.id),experiment=makeDoc('实验记录模板',research.id),personal=makeDoc('个人工作台')
 road.body=[{type:'heading',props:{level:2},content:'基本概念'},{type:'paragraph',content:'路网可抽象为有向图 G=(V,E)，边表示路段，路径成本是所经过边成本之和。'},{type:'heading',props:{level:2},content:'Dijkstra 算法'},{type:'codeBlock',content:'初始化起点距离为 0；反复选取未访问的最小距离节点，松弛其出边。'},{type:'checkListItem',content:'检查边权是否非负'}]
 flow.body=[{type:'heading',props:{level:2},content:'交通流基本变量'},{type:'paragraph',content:'流量 q、密度 k 与速度 v 的基本关系：q = k · v。'}]
 reading.body=[{type:'heading',props:{level:2},content:'文献阅读模板'},{type:'paragraph',content:'题目、作者、问题、方法和主要结论。'},{type:'checkListItem',content:'记录值得追问的问题'}]
 experiment.body=[{type:'heading',props:{level:2},content:'实验记录'},{type:'paragraph',content:'实验目的：'},{type:'paragraph',content:'输入数据与参数：'},{type:'paragraph',content:'结果：'},{type:'paragraph',content:'复现步骤：'}]
 const docs=[welcome,traffic,road,flow,research,reading,experiment,personal];for(const d of docs)d.text=plainText(d.body);return docs
}
export async function init() { await db.transaction('rw',db.documents,db.settings,db.literature,async()=>{ if(!await db.settings.get('initialized')){await db.documents.bulkAdd(seedDocuments());await db.settings.put({key:'initialized',value:'1'})}if(!await db.settings.get('literature_initialized')){const docs=await db.documents.toArray();const note=docs.find(d=>d.title==='文献阅读笔记')?.id??null;await db.literature.bulkAdd(seedLiterature(note));await db.settings.put({key:'literature_initialized',value:'1'})} }) }
export async function save(id:string, revision:number, body:unknown[], text:string) { return db.transaction('rw',db.documents,async()=>{ const d=await db.documents.get(id); if(!d || d.deletedAt) throw new Error('文档不存在或已删除'); if(d.revision!==revision) throw new Error('版本冲突，请重新打开文档'); const updated={...d,body,text,revision:revision+1,updatedAt:now()}; await db.documents.put(updated); return updated }) }
export async function move(id:string,parentId:string|null) { await db.transaction('rw',db.documents,async()=>{ const all=await db.documents.toArray(); const doc=all.find(x=>x.id===id); if(!doc || doc.deletedAt) throw new Error('文档不存在或已删除'); let p=parentId; const seen=new Set<string>(); while(p){if(p===id || seen.has(p)) throw new Error('不能移动到自身或后代'); seen.add(p); const parent=all.find(x=>x.id===p); if(!parent || parent.deletedAt) throw new Error('父文档不存在或已删除'); p=parent.parentId} await db.documents.update(id,{parentId,updatedAt:now()}) }) }
export async function trash(id:string) { await db.transaction('rw',db.documents,async()=>{const all=await db.documents.toArray(); const ids=new Set([id]); let changed=true; while(changed){changed=false; for(const d of all) if(!d.deletedAt && d.parentId && ids.has(d.parentId) && !ids.has(d.id)){ids.add(d.id); changed=true}} const batch=crypto.randomUUID(), time=now(); for(const key of ids) await db.documents.update(key,{deletedAt:time,deletionBatch:batch})}) }
export async function restore(id:string) { await db.transaction('rw',db.documents,async()=>{const root=await db.documents.get(id); if(!root?.deletionBatch) return; const all=await db.documents.toArray(); const parent=all.find(d=>d.id===root.parentId); if(root.parentId && (!parent || parent.deletedAt)) await db.documents.update(id,{parentId:null}); for(const d of all.filter(x=>x.deletionBatch===root.deletionBatch)) await db.documents.update(d.id,{deletedAt:null,deletionBatch:null})}) }
export function plainText(value:unknown):string { if(typeof value==='string') return value; if(Array.isArray(value)) return value.map(plainText).filter(Boolean).join(' '); if(value && typeof value==='object'){const x=value as Record<string,unknown>; return [typeof x.text==='string'?x.text:'',plainText(x.content),plainText(x.children),plainText(x.rows),plainText(x.cells)].filter(Boolean).join(' ')} return '' }
