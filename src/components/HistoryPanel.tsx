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
export function HistoryPanel({documentId,loadVersions,loadVersion,saveVersion,restoreVersion,onClose}:{documentId:string;loadVersions:()=>Promise<HistoryMeta[]>;loadVersion:(id:string)=>Promise<HistoryPreview>;saveVersion:()=>Promise<boolean>;restoreVersion:(id:string)=>Promise<void>;onClose:()=>void}){
 const {language}=usePreferences(),{ask}=useDialogs(),[versions,setVersions]=useState<HistoryMeta[]>([]),[selected,setSelected]=useState<string|null>(null),[preview,setPreview]=useState<HistoryPreview|null>(null),[busy,setBusy]=useState(false),[message,setMessage]=useState(''),[error,setError]=useState('')
 const loadRef=useRef(loadVersions)
 useEffect(()=>{loadRef.current=loadVersions},[loadVersions])
 const text=(zh:string,en:string)=>language==='en'?en:zh
 const refresh=async()=>setVersions(await loadVersions())
 useEffect(()=>{let active=true;void loadRef.current().then(items=>{if(active)setVersions(items)},e=>{if(active)setError(String(e))});return()=>{active=false}},[documentId])
 useEffect(()=>{const key=(e:KeyboardEvent)=>{if(e.key==='Escape'&&!document.querySelector('.nexus-dialog')){e.stopPropagation();onClose()}};document.addEventListener('keydown',key);return()=>document.removeEventListener('keydown',key)},[onClose])
 const select=async(id:string)=>{setBusy(true);setError('');setSelected(id);setPreview(null);try{setPreview(await loadVersion(id))}catch(e){setError(String(e))}finally{setBusy(false)}}
 const save=async()=>{setBusy(true);setError('');setMessage('');try{const added=await saveVersion();await refresh();setMessage(added?text('版本已保存','Version saved'):text('内容未变化','No changes to save'))}catch(e){setError(String(e))}finally{setBusy(false)}}
 const reasonLabel=(reason:HistoryMeta['reason'])=>language==='en'?({manual:'Manual',auto:'Automatic',switch:'Switch document',close:'Before closing',before_restore:'Before restore',restore:'Restored'} as const)[reason]:({manual:'手动',auto:'自动',switch:'切换文档',close:'关闭前',before_restore:'恢复前',restore:'恢复版本'} as const)[reason]
 const restore=async()=>{if(!selected||busy)return;if(!await ask(text('恢复此版本？当前文档将生成新的版本号，历史记录会保留。','Restore this version? The current document will receive a new revision and history will be kept.')))return;setBusy(true);setError('');try{await restoreVersion(selected);onClose()}catch(e){setError(String(e));setBusy(false)}}
 return <div className="history-overlay" onClick={onClose}><aside className="history-panel" role="dialog" aria-modal="true" aria-label={text('历史版本','Version history')} onClick={e=>e.stopPropagation()}><header><h2>{text('历史版本','Version history')}</h2><button onClick={onClose} aria-label={text('关闭','Close')}>×</button></header><div className="history-actions"><button disabled={busy} onClick={()=>void save()}>{text('保存版本','Save version')}</button><span>{text('每篇最多 100 个版本、最多保留 90 天，全局总内容最多 256 MiB；超限按最旧清理，手动版本也可能被删除。','Up to 100 versions per document, 90 days, and 256 MiB total; oldest versions are removed first, including manual versions.')}</span></div>{message&&<p role="status">{message}</p>}{error&&<p role="alert">{error}</p>}<div className="history-layout"><div className="history-list" aria-label={text('版本列表','Versions')}>{versions.length===0?<p>{text('暂无历史版本','No versions yet')}</p>:versions.map(v=><button key={v.id} disabled={busy} className={selected===v.id?'selected':''} onClick={()=>void select(v.id)}><strong>{v.title||text('未命名','Untitled')}</strong><span>{new Date(v.createdAt).toLocaleString(language==='en'?'en-US':'zh-CN')} · {reasonLabel(v.reason)} · {(v.sizeBytes/1024).toFixed(1)} KB</span></button>)}</div><div className="history-preview" aria-label={text('版本预览','Version preview')}>{preview&&selected?<><h3>{preview.title}</h3><Preview key={selected} value={preview}/><button disabled={busy} onClick={()=>void restore()}>{text('恢复此版本','Restore this version')}</button></>:<p>{text('选择一个版本查看内容','Select a version to preview')}</p>}</div></div></aside></div>
}
