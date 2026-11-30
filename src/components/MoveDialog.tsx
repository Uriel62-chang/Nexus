import { useState } from 'react'
import type { Doc } from '../data/db'

export function MoveDialog({documents,sourceId,onClose,onMove}:{documents:Doc[];sourceId:string;onClose:()=>void;onMove:(parentId:string|null)=>Promise<void>}) {
 const [target,setTarget]=useState<string|null|undefined>(undefined)
 const [collapsed,setCollapsed]=useState<Set<string>>(new Set())
 const [busy,setBusy]=useState(false),[error,setError]=useState('')
 const source=documents.find(d=>d.id===sourceId)
 const children=(parentId:string|null)=>documents.filter(d=>d.parentId===parentId).sort((a,b)=>a.order-b.order)
 const renderTree=(parentId:string|null,depth:number,blocked:boolean):React.ReactNode=>children(parentId).map(doc=>{
  const descendants=children(doc.id),disabled=blocked||doc.id===sourceId,isCollapsed=collapsed.has(doc.id)
  return <div key={doc.id}><div className={'move-tree-row'+(target===doc.id?' selected':'')+(disabled?' disabled':'')} style={{paddingLeft:12+depth*22}}>
   {descendants.length?<button type="button" className="move-tree-expand" aria-label={`${isCollapsed?'展开':'折叠'} ${doc.title||'未命名'}`} aria-expanded={!isCollapsed} onClick={()=>setCollapsed(old=>{const next=new Set(old);if(next.has(doc.id))next.delete(doc.id);else next.add(doc.id);return next})}>{isCollapsed?'▸':'▾'}</button>:<span className="move-tree-spacer"/>}
   <label><input type="radio" name="move-target" value={doc.id} checked={target===doc.id} disabled={disabled||busy} onChange={()=>setTarget(doc.id)}/><span>{doc.title||'未命名'}</span>{doc.id===sourceId&&<small>（当前文档）</small>}</label>
  </div>{!isCollapsed&&renderTree(doc.id,depth+1,disabled)}</div>
 })
 const confirmMove=async()=>{if(target===undefined||busy)return;setBusy(true);setError('');try{await onMove(target)}catch(e){setError(`移动失败：${String(e)}`);setBusy(false)}}
 return <div className="overlay" onClick={()=>{if(!busy)onClose()}}><div className="dialog move-dialog" role="dialog" aria-modal="true" aria-label="移动文档" onClick={e=>e.stopPropagation()}>
  <h3>移动文档</h3><p>将“{source?.title||'未命名'}”移动到所选位置下</p>
  <div className="move-tree" aria-label="选择目标位置"><div className={'move-tree-row'+(target===null?' selected':'')}><span className="move-tree-spacer"/><label><input type="radio" name="move-target" checked={target===null} disabled={busy} onChange={()=>setTarget(null)}/><span>顶级</span></label></div>{renderTree(null,0,false)}</div>
  {error&&<p className="move-error" role="alert">{error}</p>}
  <div className="move-dialog-actions"><button type="button" disabled={busy} onClick={onClose}>取消</button><button type="button" className="move-confirm" disabled={target===undefined||busy} onClick={()=>void confirmMove()}>{busy?'移动中…':'确认'}</button></div>
 </div></div>
}
