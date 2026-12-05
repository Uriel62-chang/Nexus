import { useTranslation, usePreferences, localizeError } from '../i18n'
import { useState } from 'react'
import { isFolder, type Doc } from '../data/documentModel'
import { NodeIcon } from './NodeIcon'

export function MoveDialog({documents,sourceId,sourceIds,onClose,onMove}:{documents:Doc[];sourceId:string;sourceIds?:string[];onClose:()=>void;onMove:(parentId:string|null)=>Promise<void>}) {
 const t=useTranslation(),{language}=usePreferences()
 const [target,setTarget]=useState<string|null|undefined>(undefined)
 const [collapsed,setCollapsed]=useState<Set<string>>(new Set())
 const [busy,setBusy]=useState(false),[error,setError]=useState('')
 const source=documents.find(d=>d.id===sourceId)
 const children=(parentId:string|null)=>documents.filter(d=>d.parentId===parentId).sort((a,b)=>a.order-b.order)
 const renderTree=(parentId:string|null,depth:number,blocked:boolean):React.ReactNode=>children(parentId).map(doc=>{
  const descendants=children(doc.id),disabled=blocked||(sourceIds??[sourceId]).includes(doc.id),isCollapsed=collapsed.has(doc.id)
  return <div key={doc.id}><div className={'move-tree-row'+(target===doc.id?' selected':'')+(disabled?' disabled':'')} style={{paddingLeft:12+depth*22}}>
   {descendants.length?<button type="button" className="move-tree-expand" aria-label={`${t(isCollapsed?'展开':'折叠')} ${doc.title||t('未命名')}`} aria-expanded={!isCollapsed} onClick={()=>setCollapsed(old=>{const next=new Set(old);if(next.has(doc.id))next.delete(doc.id);else next.add(doc.id);return next})}>{isCollapsed?'▸':'▾'}</button>:<span className="move-tree-spacer"/>}
   <label><input type="radio" name="move-target" value={doc.id} checked={target===doc.id} disabled={disabled||busy} onChange={()=>setTarget(doc.id)}/><NodeIcon folder={isFolder(doc)} className="move-node-icon"/><span>{doc.title||t('未命名')}</span>{doc.id===sourceId&&<small>{t('（当前文档）')}</small>}</label>
  </div>{!isCollapsed&&renderTree(doc.id,depth+1,disabled)}</div>
 })
 const confirmMove=async()=>{if(target===undefined||busy)return;setBusy(true);setError('');try{await onMove(target)}catch(e){setError(`${language==='en'?'Move failed':'移动失败'}：${localizeError(language,e)}`);setBusy(false)}}
 return <div className="overlay" onClick={()=>{if(!busy)onClose()}}><div className="dialog move-dialog" role="dialog" aria-modal="true" aria-label={sourceIds?(language==='en'?'Move selected items':'移动所选项目'):t(source&&isFolder(source)?'移动目录':'移动文档')} onClick={e=>e.stopPropagation()}>
  <h3>{sourceIds?(language==='en'?'Move selected items':'移动所选项目'):t(source&&isFolder(source)?'移动目录':'移动文档')}</h3><p>{sourceIds?(language==='en'?`Move ${sourceIds.length} selected items to the selected destination`:`将选中的 ${sourceIds.length} 项移动到所选位置下`):(language==='en'?`Move “${source?.title||t('未命名')}” under the selected destination`:`将“${source?.title||t('未命名')}”移动到所选位置下`)}</p>
  <div className="move-tree" aria-label={t('选择目标位置')}>{renderTree(null,0,false)}</div><label className="move-root-option"><input type="radio" name="move-target" checked={target===null} disabled={busy} onChange={()=>setTarget(null)}/> {t('移至顶层')}</label>
  {error&&<p className="move-error" role="alert">{error}</p>}
  <div className="move-dialog-actions"><button type="button" disabled={busy} onClick={onClose}>{t('取消')}</button><button type="button" className="move-confirm" disabled={target===undefined||busy} onClick={()=>void confirmMove()}>{t(busy?'移动中…':'确认')}</button></div>
 </div></div>
}
