import { zh } from '@blocknote/core/locales'
import { closeHistory } from 'prosemirror-history'
import { filterSuggestionItems, insertOrUpdateBlockForSlashMenu } from '@blocknote/core'
import { useCallback, useEffect, useRef, useState } from 'react'
import { useCreateBlockNote, SuggestionMenuController, getDefaultReactSlashMenuItems, FormattingToolbarController, FormattingToolbar, BasicTextStyleButton, getFormattingToolbarItems, type FormattingToolbarProps } from '@blocknote/react'
import { BlockNoteView } from '@blocknote/mantine'
import { editorSchema } from './referenceSchema'
import { displayMathInput, markDisplayMath, parseDisplayMath } from './displayMath'
import { inlineMathInput, markInlineMath, restoreInlineMath } from './inlineMath'
import { installFormattingSelectionGuard } from './formattingSelection'
import { localImageData } from '../data/images'
import { SaveQueue, type SaveState } from '../data/saveQueue'
import { type Doc } from '../data/db'
import { save } from '../data/repository'
import { download } from '../data/download'

function NexusFormattingToolbar(props:FormattingToolbarProps){
 const items=getFormattingToolbarItems(props.blockTypeSelectItems)
 return <FormattingToolbar {...props}>{items.slice(0,12)}<BasicTextStyleButton key="inlineCodeStyleButton" basicTextStyle="code"/>{items.slice(12)}</FormattingToolbar>
}

export function Editor({doc,documents,onSaved,register,onError,titleSaving,titleFailed}:{doc:Doc;documents:Doc[];onSaved:(d:Doc)=>void;register:(flush:()=>Promise<boolean>)=>void;onError:(error:string)=>void;titleSaving:boolean;titleFailed:boolean}) {
  const [uploadError,setUploadError]=useState(''),[uploading,setUploading]=useState(0)
  const uploads=useRef(new Set<Promise<string>>())
  const editor=useCreateBlockNote({schema:editorSchema,dictionary:zh,extensions:[displayMathInput,inlineMathInput],pasteHandler:({event,editor,defaultPasteHandler})=>{
    const view=editor.prosemirrorView,selection=view.state.selection,block=editor.getTextCursorPosition().block
    const text=event.clipboardData?.getData('text/plain')
    const latex=text===undefined?undefined:parseDisplayMath(text)
    if(!view.composing && block.type!=='codeBlock' && !selection.$to.parent.type.spec.code && Array.isArray(block.content) && !selection.$from.marks().some(mark=>mark.type.spec.code)){
      const empty=selection.empty && block.content.length===0
      if(latex && empty && block.type==='paragraph'){editor.updateBlock(block,{type:'formula',props:{latex}});return true}
      if(text && (!latex || empty || !selection.empty)){
        const marked=markDisplayMath(text)
        const inline=markInlineMath(marked.markdown)
        if([...marked.formulas.values()].some(value=>value.latex) || inline.formulas.size){
          const parsed=editor.tryParseMarkdownToBlocks(inline.markdown)
          let found=0
          const blocks=parsed.map(item=>{
            if(item.type==='paragraph' && item.children.length===0 && Array.isArray(item.content) && item.content.length===1 && item.content[0].type==='text' && 'text' in item.content[0] && typeof item.content[0].text==='string'){
              const value=marked.formulas.get(item.content[0].text)
              if(value){found++;return value.latex?{type:'formula' as const,props:{latex:value.latex}}:{type:'paragraph' as const,content:value.raw}}
            }
            return item
          })
          const restored=restoreInlineMath(blocks,inline.formulas)
          if(found===marked.formulas.size && restored.found===inline.formulas.size){view.dispatch(closeHistory(view.state.tr));const result=restored.value as typeof blocks;if(empty && block.type==='paragraph')editor.replaceBlocks([block],result);else editor.pasteHTML(editor.blocksToFullHTML(result),true);return true}
        }
      }
    }
    return text?.startsWith('$$') ? defaultPasteHandler({plainTextAsMarkdown:false}) : defaultPasteHandler()
  },initialContent:doc.body.length ? doc.body as never : undefined,uploadFile:(file:File)=>{const task=localImageData(file).then(data=>{setUploadError('');return data},e=>{setUploadError(e instanceof Error?e.message:String(e));throw e});uploads.current.add(task);setUploading(uploads.current.size);void task.then(()=>{uploads.current.delete(task);setUploading(uploads.current.size)},()=>{uploads.current.delete(task);setUploading(uploads.current.size)});return task}})
  useEffect(()=>installFormattingSelectionGuard(editor),[editor])
  const [status,setStatus]=useState<SaveState>('已保存')
  const [queue]=useState(()=>new SaveQueue(doc.id,doc.revision,save,onSaved,setStatus))
  const flush=useCallback(async()=>{let waited=false;while(uploads.current.size){waited=true;await Promise.allSettled([...uploads.current])}if(waited)await new Promise<void>(resolve=>setTimeout(resolve,0));return queue.flush()},[queue])
  useEffect(()=>{register(flush); const before=(e:BeforeUnloadEvent)=>{if(queue.unsaved||uploads.current.size){e.preventDefault();e.returnValue=''}};window.addEventListener('beforeunload',before);return()=>{window.removeEventListener('beforeunload',before);queue.dispose()}},[flush,queue,register])
  function change(){queue.update(editor.document)}
  return <>{uploadError&&<div className="error" role="alert">{uploadError} <button onClick={()=>setUploadError('')}>关闭</button></div>}<button onClick={()=>void (async()=>{if(!await flush())return; const markdown=await editor.blocksToMarkdownLossy(editor.document);await download((doc.title||'未命名')+'.md',markdown,'text/markdown;charset=utf-8')})().catch(e=>onError(`导出失败：${String(e)}`))}>导出 Markdown（高级块可能有损）</button><div className="save-status">{uploading?'上传中':titleSaving?'保存中':titleFailed?'保存失败':status} {status==='保存失败'&&<button onClick={()=>void flush()}>重试</button>}</div><BlockNoteView editor={editor} onChange={change} theme="light" slashMenu={false} formattingToolbar={false}><FormattingToolbarController formattingToolbar={NexusFormattingToolbar}/><SuggestionMenuController triggerCharacter="/" getItems={async query=>filterSuggestionItems([...getDefaultReactSlashMenuItems(editor).filter(item=>![zh.slash_menu.file.title,zh.slash_menu.audio.title,zh.slash_menu.video.title].includes(item.title)),{title:'公式',aliases:['公式','math','latex'],group:'插入',onItemClick:()=>insertOrUpdateBlockForSlashMenu(editor,{type:'formula'})}],query)}/><SuggestionMenuController triggerCharacter="[[" getItems={async query=>documents.filter(d=>!d.deletedAt && d.title.toLowerCase().includes(query.toLowerCase())).slice(0,20).map(d=>({title:d.title||'未命名',onItemClick:()=>editor.insertInlineContent([{type:'docRef',props:{targetId:d.id,label:d.title||'未命名'}},' '])}))}/></BlockNoteView></>
}
