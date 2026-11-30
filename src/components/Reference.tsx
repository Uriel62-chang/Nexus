import { usePreferences, useTranslation } from '../i18n'
import { useSyncExternalStore } from 'react'
import { getSnapshot, subscribe } from './referenceEnvironment'
export function Reference({id,label}:{id:string;label:string}){
 const t=useTranslation(),{language}=usePreferences()
 const state=useSyncExternalStore(subscribe,getSnapshot,getSnapshot)
 const target=state.docs.find(d=>d.id===id);const available=target&&!target.deletedAt
 return <span className={available?'doc-reference':'doc-reference unavailable'} contentEditable={false} role="link" tabIndex={available?0:-1} onClick={e=>{e.preventDefault();if(available)state.open(id)}} onKeyDown={e=>{if(e.key==='Enter'&&available){e.preventDefault();state.open(id)}}}>{available?target.title||t('未命名'):target?t('文档已删除'):language==='en'?`${label||'Document'} (unavailable)`:`${label||'文档'}（不可用）`}</span>
}
