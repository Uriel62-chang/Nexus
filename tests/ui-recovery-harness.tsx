import { useState } from 'react'
import { createRoot } from 'react-dom/client'
import '../src/index.css'
import '../src/App.css'
import { RecoveryCenter } from '../src/components/RecoveryCenter'
export function Harness(){
 const [mode,setMode]=useState<'restore'|'rescue'|null>('restore'),[action,setAction]=useState('')
 return <><button onClick={()=>setMode('restore')}>打开恢复</button><button onClick={()=>setMode('rescue')}>打开救援</button><p role="status">{action}</p>{mode&&<RecoveryCenter mode={mode} english={false} currentPath={'D:\\data\\active.sqlite3'} onClose={()=>setMode(null)} onChooseFile={()=>setAction('choose')} onRestorePrevious={()=>setAction('previous')} onRestoreFile={path=>setAction(path)} onSaveWithoutHistory={()=>setAction('without-history')} onExportRaw={()=>setAction('raw')} list={async()=>({directory:'D:\\data',registryWarning:new URLSearchParams(window.location.search).has('registry-error')?'清单损坏':null,items:[{name:'good.nexus',kind:'before',bytes:1200,modified:'2026-12-04T01:00:00Z',registered:true},{name:'bad.nexus',kind:'before',bytes:10,modified:'2026-12-03T01:00:00Z',registered:false},{name:'raw',kind:'raw',bytes:0,modified:'',registered:true}]})} inspect={async path=>{if(path.endsWith('bad.nexus'))throw Error('文件损坏');return {documents:2,literature:1,history:3,checksum:'verified',createdAt:null}}} inspectPrevious={async()=>({documents:1,literature:0,history:0,checksum:'unavailable',createdAt:null,path:'D:\\data\\previous.sqlite3'})}/>}</>
}
createRoot(document.getElementById('root')!).render(<Harness/>)
