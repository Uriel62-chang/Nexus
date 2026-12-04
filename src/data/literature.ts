export type ReadingStatus='未读'|'阅读中'|'已完成'
export type LiteratureKind='论文'|'报告'|'教材'|'其他'
export interface Literature { id:string;title:string;authors:string;year:number|null;status:ReadingStatus;kind:LiteratureKind;noteId:string|null;pdfPath?:string|null;createdAt:string;updatedAt:string }
export function newLiterature():Literature{const now=new Date().toISOString();return {id:crypto.randomUUID(),title:'',authors:'',year:null,status:'未读',kind:'论文',noteId:null,createdAt:now,updatedAt:now}}
export function seedLiterature(noteId:string|null):Literature[]{return (['未读','阅读中','已完成'] as const).map((status,i)=>({...newLiterature(),title:`演示占位文献 ${i+1}`,authors:'演示占位',status,noteId}))}
export function validPdfPath(path:string):boolean {
 const value=path.replace(/\//g,'\\');if(value.length>32760||Array.from(value).some(char=>char.charCodeAt(0)<32))return false;const normal=value.startsWith('\\\\?\\')?value.slice(4):value;if(!/^[a-zA-Z]:\\/i.test(normal)||!/\.pdf$/i.test(normal))return false;return normal.slice(3).split('\\').every(part=>!!part&&part!=='.'&&part!=='..'&&!/[:*?"<>|]/.test(part))
}
export function validLiterature(value:unknown,ids:Set<string>):value is Literature {
 if(!value||typeof value!=='object')return false
 const d=value as Literature
 return typeof d.id==='string'&&/^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i.test(d.id)&&typeof d.title==='string'&&d.title.trim().length>0&&typeof d.authors==='string'&&(d.year===null||(Number.isInteger(d.year)&&d.year>=0&&d.year<=9999))&&['未读','阅读中','已完成'].includes(d.status)&&['论文','报告','教材','其他'].includes(d.kind)&&(d.noteId===null||(typeof d.noteId==='string'&&ids.has(d.noteId)))&&typeof d.createdAt==='string'&&!Number.isNaN(Date.parse(d.createdAt))&&typeof d.updatedAt==='string'&&!Number.isNaN(Date.parse(d.updatedAt))
}
