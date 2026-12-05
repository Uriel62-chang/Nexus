import { zh, en } from '@blocknote/core/locales'
import { usePreferences, useTranslation, localizeError } from '../i18n'
import { closeHistory, undo, redo } from 'prosemirror-history'
import { Selection, TextSelection } from 'prosemirror-state'
import { filterSuggestionItems, insertOrUpdateBlockForSlashMenu } from '@blocknote/core'
import { SuggestionMenu } from '@blocknote/core/extensions'
import { syntaxHighlighting } from './syntaxHighlighting'
import { detectPastedLanguage } from './codeBlock'
import { installCodeIndentation } from './codeIndentation'
import { installCodeBoundary } from './codeBoundary'
import { installEmptyParagraphFocus } from './emptyParagraphFocus'
import { installLeadingEmptyParagraphBackspace } from './leadingEmptyParagraph'
import { useCallback, useEffect, useRef, useState } from 'react'
import { createPortal } from 'react-dom'
import { useCreateBlockNote, SuggestionMenuController, getDefaultReactSlashMenuItems, FormattingToolbarController, FormattingToolbar, BasicTextStyleButton, getFormattingToolbarItems, type FormattingToolbarProps } from '@blocknote/react'
import { BlockNoteView } from '@blocknote/mantine'
import { editorSchema } from './referenceSchema'
import { displayMathInput, markDisplayMath, parseDisplayMath } from './displayMath'
import { inlineMathInput, markInlineMath, restoreInlineMath } from './inlineMath'
import { installFormattingSelectionGuard } from './formattingSelection'
import { localImageData } from '../data/images'
import { SaveQueue, type SaveState } from '../data/saveQueue'
import { makeDoc, isFolder, plainText, type Doc } from '../data/documentModel'
import { extractReferences, sanitizeReferences } from '../data/references'
import { download } from '../data/download'
import { save, addRecoveryCopy } from '../data/repository'

function NexusFormattingToolbar(props:FormattingToolbarProps){
 const items=getFormattingToolbarItems(props.blockTypeSelectItems)
 return <FormattingToolbar {...props}>{items.slice(0,12)}<BasicTextStyleButton key="inlineCodeStyleButton" basicTextStyle="code"/>{items.slice(12)}</FormattingToolbar>
}

export function Editor({doc,documents,onSaved,onRecovered,register,registerDraft,titleSaving,titleFailed,generation,waitForTitles,onExportSnapshot}:{doc:Doc;documents:Doc[];onSaved:(d:Doc)=>void;onRecovered:(d:Doc)=>Promise<void>;register:(flush:()=>Promise<boolean>)=>()=>void;registerDraft:(getter:(()=>Promise<{title:string;body:unknown[]}>)|null)=>void;titleSaving:boolean;titleFailed:boolean;generation:number;waitForTitles:()=>Promise<void>;onExportSnapshot:()=>Promise<void>}) {
  const {language,theme}=usePreferences(),t=useTranslation(),dictionary=language==='en'?en:zh
  const [uploadError,setUploadError]=useState(''),[uploading,setUploading]=useState(0),[recovering,setRecovering]=useState(false)
  const uploads=useRef(new Set<Promise<string>>())
  const editor=useCreateBlockNote({schema:editorSchema,dictionary,extensions:[displayMathInput,inlineMathInput,syntaxHighlighting],pasteHandler:({event,editor,defaultPasteHandler})=>{
    const view=editor.prosemirrorView,selection=view.state.selection,block=editor.getTextCursorPosition().block
    const text=event.clipboardData?.getData('text/plain')
    const latex=text===undefined?undefined:parseDisplayMath(text)
    if(text && block.type==='codeBlock' && block.props.language==='text' && Array.isArray(block.content) && block.content.length===0 && selection.empty && !view.composing){
      const id=block.id
      void detectPastedLanguage(text).then(language=>{const current=editor.getBlock(id);if(language && current?.type==='codeBlock' && current.props.language==='text' && Array.isArray(current.content) && current.content.map(item=>'text' in item?item.text:'').join('')===text)editor.updateBlock(id,{props:{language}})})
    }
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
  },initialContent:doc.body.length ? doc.body as never : undefined,uploadFile:(file:File)=>{const task=localImageData(file).then(data=>{setUploadError('');return data},e=>{setUploadError(localizeError(language,e));throw e});uploads.current.add(task);setUploading(uploads.current.size);void task.then(()=>{uploads.current.delete(task);setUploading(uploads.current.size)},()=>{uploads.current.delete(task);setUploading(uploads.current.size)});return task}})
  useEffect(()=>installFormattingSelectionGuard(editor),[editor])
  useEffect(()=>installCodeIndentation(editor),[editor])
  useEffect(()=>installCodeBoundary(editor),[editor])
  useEffect(()=>installEmptyParagraphFocus(editor),[editor])
  useEffect(()=>installLeadingEmptyParagraphBackspace(editor),[editor])
  useEffect(()=>{const view=editor.prosemirrorView;const onKeyDown=(event:KeyboardEvent)=>{if(event.target instanceof Element && event.target.closest('select,button,input,textarea'))return;if(event.key!=='ArrowDown'||event.shiftKey||event.ctrlKey||event.altKey||event.metaKey||event.isComposing||view.composing||editor.getExtension(SuggestionMenu)?.shown())return;const selection=view.state.selection;if(!(selection instanceof TextSelection)||!selection.empty||!selection.$head.sameParent(Selection.atEnd(view.state.doc).$head)||!view.endOfTextblock('down'))return;if(!view.dom.querySelector('.bn-trailing-block'))return;const last=editor.document.at(-1);if(!last)return;let finalBlock=last;while(finalBlock.children.length)finalBlock=finalBlock.children[finalBlock.children.length-1];if(editor.getTextCursorPosition().block.id!==finalBlock.id)return;event.preventDefault();event.stopPropagation();editor.transact(tr=>{const [block]=editor.insertBlocks([{type:'paragraph'}],last,'after');editor.setTextCursorPosition(block,'start');tr.scrollIntoView()});view.focus()};view.dom.addEventListener('keydown',onKeyDown,true);return()=>view.dom.removeEventListener('keydown',onKeyDown,true)},[editor])
  const [status,setStatus]=useState<SaveState>('已保存'),[toolbar,setToolbar]=useState<HTMLElement|null>(null),[historyToolbar,setHistoryToolbar]=useState<HTMLElement|null>(null)
  useEffect(()=>{setToolbar(document.getElementById('document-save-status'));setHistoryToolbar(document.getElementById('document-undo-redo'))},[])
  const settleUploads=useCallback(async()=>{let waited=false;while(uploads.current.size){waited=true;await Promise.allSettled([...uploads.current])}if(waited)await new Promise<void>(resolve=>setTimeout(resolve,0))},[])
  const [queue]=useState(()=>new SaveQueue(doc.id,doc.revision,(id,revision,body,text)=>save(id,revision,body,text,generation),onSaved,setStatus))
  const flush=useCallback(async()=>{await settleUploads();return queue.flush()},[queue,settleUploads])
  useEffect(()=>{const unregister=register(flush); const before=(e:BeforeUnloadEvent)=>{if(queue.unsaved||uploads.current.size){e.preventDefault();e.returnValue=''}};window.addEventListener('beforeunload',before);return()=>{window.removeEventListener('beforeunload',before);unregister();queue.dispose()}},[flush,queue,register])
  useEffect(()=>{registerDraft(async()=>{await settleUploads();return {title:doc.title,body:structuredClone(editor.document)}});return()=>registerDraft(null)},[editor,doc.title,registerDraft,settleUploads])
  const downloadDraft=async()=>{try{await settleUploads();const body=structuredClone(editor.document);await download((doc.title||'未命名')+'-未保存正文.json',JSON.stringify({title:doc.title,body},null,2),'application/json')}catch(e){setUploadError(localizeError(language,e))}}
  const recoverCopy=async()=>{if(recovering||titleSaving||uploading>0)return;setRecovering(true);try{await waitForTitles();await settleUploads();const raw=structuredClone(editor.document),snapshot=JSON.stringify(raw),validIds=new Set(documents.filter(item=>!item.deletedAt&&!isFolder(item)).map(item=>item.id)),body=sanitizeReferences(raw,validIds) as unknown[],copy=makeDoc((doc.title||t('未命名'))+(language==='en'?' (recovered copy)':'（恢复副本）'),null);copy.body=body;copy.text=plainText(body);copy.links=extractReferences(body);await addRecoveryCopy(copy,generation);if(JSON.stringify(editor.document)!==snapshot||!queue.discard()){setUploadError(language==='en'?'A copy was saved, but newer edits remain unsaved.':'已保存恢复副本，但当前还有更新的未保存内容。');return}await onRecovered(copy)}catch(e){setUploadError(localizeError(language,e))}finally{setRecovering(false)}}
  function change(){queue.update(editor.document)}
  return <>{uploadError&&<div className="error" role="alert">{uploadError} <button onClick={()=>setUploadError('')}>{t('关闭')}</button></div>}{toolbar&&createPortal(<div className="save-status"><span className={"save-status-chip "+((status==='保存失败'||titleFailed)?'is-error':'')} role="status">{!uploading&&!titleSaving&&!titleFailed&&status==='已保存'&&<svg viewBox="0 0 24 24" fill="none" aria-hidden="true"><path d="m5 12 4 4L19 6" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round"/></svg>}{t(uploading?'上传中':titleSaving?'保存中':titleFailed?'保存失败':status)}</span>{status==='保存失败'&&<button onClick={()=>void flush()}>{t('重试')}</button>}{(status==='保存失败'||titleFailed)&&<><button onClick={()=>void onExportSnapshot()}>{language==='en'?'Export saved snapshot':'导出已保存快照'}</button><button disabled={recovering||titleSaving||uploading>0} onClick={()=>void recoverCopy()}>{language==='en'?'Save as copy':'另存为副本'}</button><button onClick={()=>void downloadDraft()}>{language==='en'?'Download unsaved content':'下载未保存正文'}</button></>}</div>,toolbar)}{historyToolbar&&createPortal(<div className="document-toolbar-group" role="group" aria-label={language==='en'?'Editing history':'编辑历史'}><button type="button" className="document-icon-button" aria-label={language==='en'?'Undo':'撤销'} title={language==='en'?'Undo':'撤销'} onMouseDown={e=>e.preventDefault()} onClick={()=>{const view=editor.prosemirrorView;undo(view.state,view.dispatch);view.focus()}}><svg viewBox="0 0 24 24" fill="none" aria-hidden="true"><path d="M9 7 5 11l4 4M5 11h8a5 5 0 0 1 5 5" stroke="currentColor" strokeWidth="1.7" strokeLinecap="round" strokeLinejoin="round"/></svg></button><button type="button" className="document-icon-button" aria-label={language==='en'?'Redo':'重做'} title={language==='en'?'Redo':'重做'} onMouseDown={e=>e.preventDefault()} onClick={()=>{const view=editor.prosemirrorView;redo(view.state,view.dispatch);view.focus()}}><svg viewBox="0 0 24 24" fill="none" aria-hidden="true"><path d="m15 7 4 4-4 4m4-4h-8a5 5 0 0 0-5 5" stroke="currentColor" strokeWidth="1.7" strokeLinecap="round" strokeLinejoin="round"/></svg></button></div>,historyToolbar)}<BlockNoteView editor={editor} onChange={change} theme={theme} slashMenu={false} formattingToolbar={false}><FormattingToolbarController formattingToolbar={NexusFormattingToolbar}/><SuggestionMenuController triggerCharacter="/" getItems={async query=>filterSuggestionItems([...getDefaultReactSlashMenuItems(editor).filter(item=>![dictionary.slash_menu.file.title,dictionary.slash_menu.audio.title,dictionary.slash_menu.video.title].includes(item.title)),{title:t('公式'),aliases:['公式','math','formula','latex'],group:t('插入'),onItemClick:()=>insertOrUpdateBlockForSlashMenu(editor,{type:'formula'})}],query)}/><SuggestionMenuController triggerCharacter="[[" getItems={async query=>documents.filter(d=>!d.deletedAt && d.kind!=='folder' && d.title.toLowerCase().includes(query.toLowerCase())).slice(0,20).map(d=>({title:d.title||t('未命名'),onItemClick:()=>editor.insertInlineContent([{type:'docRef',props:{targetId:d.id,label:d.title||t('未命名')}},' '])}))}/></BlockNoteView></>
}
