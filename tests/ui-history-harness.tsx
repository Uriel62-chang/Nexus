import { useState } from 'react'
import { createRoot } from 'react-dom/client'
import '@blocknote/core/fonts/inter.css'
import '@blocknote/mantine/style.css'
import '../src/index.css'
import '../src/App.css'
import { PreferencesContext } from '../src/i18n'
import { DialogProvider } from '../src/components/DialogProvider'
import { HistoryPanel } from '../src/components/HistoryPanel'
import * as repo from '../src/data/testRepository'
const id='00000000-0000-4000-8000-000000000001'
repo.resetUiShell()
if(new URLSearchParams(window.location.search).has('code')){
 const seed=await repo.getDocument(id)
 if(!seed)throw Error('Missing UI fixture')
 await repo.save(id,seed.revision,[{type:'codeBlock',props:{language:'cpp',name:'示例'},content:'int main() { return 42; }'},{type:'codeBlock',props:{language:'python'},content:'def hello():\n    return 42'},{type:'codeBlock',props:{language:'text'},content:'plain text stays plain'}],'code fixture',1)
}
await repo.recordHistory(id,'manual')
const doc=await repo.getDocument(id)
if(!doc)throw Error('Missing UI fixture')
await repo.save(id,doc.revision,[{type:'paragraph',content:'修改后的内容'}],'修改后的内容',1)
export function Harness(){
 const [open,setOpen]=useState(true),[restored,setRestored]=useState('')
 return <PreferencesContext.Provider value={{language:'zh',theme:new URLSearchParams(window.location.search).has('dark')?'dark':'light'}}><DialogProvider>{restored&&<p role="status">{restored}</p>}{open&&<HistoryPanel documentId={id} documentTitle={doc.title} loadVersions={()=>repo.listHistory(id)} loadVersion={version=>repo.previewHistory(id,version)} saveVersion={()=>repo.recordHistory(id,'manual')} restoreVersion={async version=>{if(new URLSearchParams(window.location.search).has('delay'))await new Promise<void>(resolve=>{(window as unknown as {finishHistoryRestore:()=>void}).finishHistoryRestore=resolve});const current=await repo.getDocument(id);if(!current)throw Error('Missing document');if(new URLSearchParams(window.location.search).has('conflict'))await repo.save(id,current.revision,[{type:'paragraph',content:'并发修改'}],'并发修改',1);const result=await repo.restoreHistory(id,version,current.revision,current.title);setRestored(result.document.text)}} onClose={()=>setOpen(false)}/>}</DialogProvider></PreferencesContext.Provider>
}
createRoot(document.getElementById('root')!).render(<Harness/>)
