import { useEffect, useRef, useState } from 'react'
import { useCreateBlockNote } from '@blocknote/react'
import { BlockNoteView } from '@blocknote/mantine'
import { zh, en } from '@blocknote/core/locales'
import { editorSchema } from './referenceSchema'
import { useDialogs } from './DialogProvider'
import { usePreferences } from '../i18n'
import type { HistoryMeta, HistoryPreview } from '../data/historyModel'
import './HistoryPanel.css'

function Preview({value}:{value:HistoryPreview}){
 const {language,theme}=usePreferences()
 const editor=useCreateBlockNote({schema:editorSchema,dictionary:language==='en'?en:zh,initialContent:value.body.length?value.body as never:undefined})
 return <BlockNoteView editor={editor} theme={theme} editable={false}/>
}
export function HistoryPanel({documentId,documentTitle,loadVersions,loadVersion,saveVersion,restoreVersion,onClose}:{documentId:string;documentTitle:string;loadVersions:()=>Promise<HistoryMeta[]>;loadVersion:(id:string)=>Promise<HistoryPreview>;saveVersion:()=>Promise<boolean>;restoreVersion:(id:string)=>Promise<void>;onClose:()=>void}){
 const {language}=usePreferences(),{ask}=useDialogs(),[versions,setVersions]=useState<HistoryMeta[]>([]),[selected,setSelected]=useState<string|null>(null),[preview,setPreview]=useState<HistoryPreview|null>(null),[busy,setBusy]=useState(false),[restoring,setRestoring]=useState(false),[message,setMessage]=useState(''),[error,setError]=useState('')
 const restoringRef=useRef(false),loadRef=useRef(loadVersions),text=(zh:string,en:string)=>language==='en'?en:zh,locale=language==='en'?'en-US':'zh-CN'
 useEffect(()=>{loadRef.current=loadVersions},[loadVersions])
 useEffect(()=>{let active=true;void loadRef.current().then(items=>{if(active)setVersions(items)},e=>{if(active)setError(String(e))});return()=>{active=false}},[documentId])
 useEffect(()=>{const key=(e:KeyboardEvent)=>{if(e.key==='Escape'&&!restoringRef.current&&!document.querySelector('.nexus-dialog')){e.stopPropagation();onClose()}};document.addEventListener('keydown',key);return()=>document.removeEventListener('keydown',key)},[onClose])
 useEffect(()=>{if(!message)return;const timer=window.setTimeout(()=>setMessage(''),3000);return()=>window.clearTimeout(timer)},[message])
 const reasonLabel=(reason:HistoryMeta['reason'])=>language==='en'?({manual:'Manual',auto:'Automatic',switch:'Switch document',close:'Before closing',before_restore:'Before restore',restore:'Restored'} as const)[reason]:({manual:'手动保存',auto:'自动保存',switch:'切换文档',close:'关闭前',before_restore:'恢复前',restore:'恢复版本'} as const)[reason]
 const size=(bytes:number)=>bytes>=1024*1024?`${(bytes/1024/1024).toFixed(1)} MB`:`${(bytes/1024).toFixed(1)} KB`
 const fullTime=(value:string)=>new Date(value).toLocaleString(locale,{year:'numeric',month:'2-digit',day:'2-digit',hour:'2-digit',minute:'2-digit',second:'2-digit'})
 const dateKey=(value:string)=>new Date(value).toLocaleDateString(locale,{year:'numeric',month:'long',day:'numeric'})
 const time=(value:string)=>new Date(value).toLocaleTimeString(locale,{hour:'2-digit',minute:'2-digit',second:'2-digit'})
 const sorted=[...versions].sort((a,b)=>Date.parse(b.createdAt)-Date.parse(a.createdAt)),groups=sorted.reduce<{date:string;items:HistoryMeta[]}[]>((out,item)=>{const date=dateKey(item.createdAt),last=out.at(-1);if(last?.date===date)last.items.push(item);else out.push({date,items:[item]});return out},[]),current=versions.find(item=>item.id===selected)
 const select=async(id:string)=>{setBusy(true);setError('');setSelected(id);setPreview(null);try{setPreview(await loadVersion(id))}catch(e){setError(String(e))}finally{setBusy(false)}}
 const save=async()=>{setBusy(true);setError('');setMessage('');try{const added=await saveVersion();setVersions(await loadVersions());setMessage(added?text('版本已保存','Version saved'):text('内容未变化','No changes to save'))}catch(e){setError(String(e))}finally{setBusy(false)}}
 const restore=async()=>{if(!selected||!current||busy||restoringRef.current)return;restoringRef.current=true;setRestoring(true);setBusy(true);try{const info=`${fullTime(current.createdAt)} · ${reasonLabel(current.reason)} · ${size(current.sizeBytes)}`;if(!await ask(text(`恢复此版本？
${info}
历史记录会保留，当前文档将生成新的版本号。应用会尝试保存恢复前的版本；若保存失败，恢复仍会继续并提示。`,`Restore this version?
${info}
History will be kept and the document will receive a new revision. The app will try to save the current version first; if that fails, restoration will continue with a warning.`)))return;setError('');await restoreVersion(selected);onClose()}catch(e){setError(String(e))}finally{restoringRef.current=false;setRestoring(false);setBusy(false)}}
 return <div className="history-overlay" onClick={()=>{if(!restoringRef.current)onClose()}}><aside className="history-panel" role="dialog" aria-modal="true" aria-label={text('历史版本','Version history')} onClick={e=>e.stopPropagation()}>
  <header className="history-header"><div className="history-heading"><svg viewBox="0 0 24 24" fill="none" aria-hidden="true"><path d="M4 12a8 8 0 1 0 2.3-5.6L4 9m0-5v5h5m3-2v5l3 2" stroke="currentColor" strokeWidth="1.7" strokeLinecap="round" strokeLinejoin="round"/></svg><div><h2>{text('历史版本','Version history')}</h2><p title={documentTitle}>{documentTitle||text('未命名','Untitled')}</p></div></div><div className="history-header-actions"><details className="history-info"><summary aria-label={text('版本保留规则','Version retention rules')} title={text('版本保留规则','Version retention rules')}><svg viewBox="0 0 24 24" fill="none" aria-hidden="true"><circle cx="12" cy="12" r="9" stroke="currentColor" strokeWidth="1.7"/><path d="M12 11v5m0-8h.01" stroke="currentColor" strokeWidth="1.7" strokeLinecap="round"/></svg></summary><div>{text('每篇最多 100 个版本、最多保留 90 天，全局总内容最多 256 MiB；超限按最旧清理，手动版本也可能被删除。','Up to 100 versions per document, 90 days, and 256 MiB total; oldest versions are removed first, including manual versions.')}</div></details><button className="history-save" disabled={busy} onClick={()=>void save()}>{text('保存版本','Save version')}</button><button className="history-close" disabled={restoring} onClick={onClose} aria-label={text('关闭','Close')}><svg viewBox="0 0 24 24" fill="none" aria-hidden="true"><path d="m6 6 12 12M18 6 6 18" stroke="currentColor" strokeWidth="1.7" strokeLinecap="round"/></svg></button></div></header>
  {message&&<div className="history-toast" role="status">{message}</div>}{error&&<div className="history-error" role="alert">{error}</div>}
  <div className="history-layout"><div className="history-list" aria-label={text('版本列表','Versions')}>{groups.length===0?<p className="history-empty">{text('暂无历史版本','No versions yet')}</p>:groups.map(group=><section className="history-date-group" key={group.date}><h3>{group.date}</h3><div className="history-timeline">{group.items.map(v=><button key={v.id} disabled={busy} className={'history-version '+(selected===v.id?'selected':'')} aria-pressed={selected===v.id} onClick={()=>void select(v.id)}><span className="history-dot"/><span className="history-version-content"><strong>{time(v.createdAt)}</strong><span><span className={v.reason==='manual'?'history-manual':''}>{reasonLabel(v.reason)}</span> · {size(v.sizeBytes)}</span></span></button>)}</div></section>)}</div>
   <div className="history-preview" aria-label={text('版本预览','Version preview')}>{preview&&selected&&current?<><div className="history-preview-meta"><div><strong>{fullTime(current.createdAt)}</strong><span>{reasonLabel(current.reason)} · {size(current.sizeBytes)}</span></div><span className="history-readonly">{text('只读预览','Read-only')}</span></div><div className="history-preview-scroll"><article className="history-paper document"><h3>{preview.title||text('未命名','Untitled')}</h3><Preview key={selected} value={preview}/></article></div><footer className="history-preview-footer"><button disabled={busy} onClick={()=>void restore()}>{text('恢复此版本','Restore this version')}</button></footer></>:<div className="history-placeholder">{busy?text('正在加载…','Loading…'):text('选择一个版本查看内容','Select a version to preview')}</div>}</div>
  </div></aside></div>
}
