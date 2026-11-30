import { TextSelection } from 'prosemirror-state'
import { closeHistory } from 'prosemirror-history'
import type { editorSchema } from './referenceSchema'

/** Keep a real editor text selection when formatting controls take focus. */
export function installFormattingSelectionGuard(editor:typeof editorSchema.BlockNoteEditor):()=>void {
 const view=editor.prosemirrorView, owner=view.dom.ownerDocument
 let saved:{anchor:number;head:number;doc:typeof view.state.doc}|undefined
 const syncFromDOM=():boolean=>{
  if(view.composing)return false
  const selection=owner.getSelection()
  if(!selection || selection.isCollapsed || !selection.anchorNode || !selection.focusNode || !view.dom.contains(selection.anchorNode) || !view.dom.contains(selection.focusNode))return false
  try{
   const anchor=view.posAtDOM(selection.anchorNode,selection.anchorOffset),head=view.posAtDOM(selection.focusNode,selection.focusOffset)
   if(anchor===head)return false
   const state=view.state, next=TextSelection.between(state.doc.resolve(anchor),state.doc.resolve(head))
   if(next.empty)return false
   if(!next.eq(state.selection))view.dispatch(state.tr.setSelection(next))
   saved={anchor:next.anchor,head:next.head,doc:view.state.doc}
   return true
  }catch{return false}
 }
 const restoreSaved=()=>{
  const state=view.state
  if(!saved || saved.doc!==state.doc)return
  try{const next=TextSelection.between(state.doc.resolve(saved.anchor),state.doc.resolve(saved.head));if(!next.empty&&!next.eq(state.selection))view.dispatch(state.tr.setSelection(next))}catch{/* The document changed; never restore an invalid selection. */}
 }
 // Inline code excludes other marks. A deliberate formatting action converts
 // just the selected code to normal text and applies the requested mark atomically.
 const formatCodeSelection=(name:string,value?:string):boolean=>{
  if(view.composing)return false
  const state=view.state,{from,to,empty}=state.selection,code=state.schema.marks.code
  const mark=state.schema.marks[name]
  if(empty || !code || !mark || !state.doc.rangeHasMark(from,to,code))return false
  const tr=closeHistory(state.tr).removeMark(from,to,code)
  if(value==='default')tr.removeMark(from,to,mark)
  else tr.addMark(from,to,mark.create(value?{stringValue:value}:undefined))
  view.dispatch(tr);view.focus();return true
 }
 const onMouseUp=(event:MouseEvent)=>{if(event.target instanceof Node && view.dom.contains(event.target))syncFromDOM()}
 const onMouseDown=(event:MouseEvent)=>{
  if(event.button!==0 || !(event.target instanceof Element))return
  const button=event.target.closest<HTMLElement>('button[data-test]')
  if(!button)return
  const name=button.getAttribute('data-test')??''
  if(button.closest('.bn-formatting-toolbar') && ['bold','italic','underline','strike','code','colors'].includes(name)){
   if(syncFromDOM())event.preventDefault()
  }else if(button.getAttribute('role')==='menuitem' && /^(text|background)-color-/.test(name)){
   if(!syncFromDOM())restoreSaved()
  }
 }
 const onClick=(event:MouseEvent)=>{
  if(event.button!==0 || !(event.target instanceof Element))return
  const button=event.target.closest<HTMLElement>('button[data-test]');if(!button)return
  const name=button.getAttribute('data-test')??''
  let applied=false
  if(button.closest('.bn-formatting-toolbar') && ['bold','italic','underline','strike'].includes(name))applied=formatCodeSelection(name)
  else if(button.getAttribute('role')==='menuitem'){
   const match=/^(text|background)-color-(default|gray|brown|red|orange|yellow|green|blue|purple|pink)$/.exec(name)
   if(match){const name=match[1]==='text'?'textColor':'backgroundColor',value=match[2],state=view.state;setTimeout(()=>{if(!view.isDestroyed && view.state.doc.eq(state.doc) && view.state.selection.eq(state.selection))formatCodeSelection(name,value)},0);return}
  }
  if(applied){event.preventDefault();event.stopPropagation()}
 }
 const onKeyDown=(event:KeyboardEvent)=>{
  const keys:Record<string,string>={b:'bold',i:'italic',u:'underline'}
  if((event.ctrlKey||event.metaKey)&&!event.altKey&&!event.shiftKey&&!event.isComposing&&keys[event.key.toLowerCase()]&&event.target instanceof Node&&view.dom.contains(event.target)){
   syncFromDOM();if(formatCodeSelection(keys[event.key.toLowerCase()])){event.preventDefault();event.stopPropagation()}
  }
 }
 owner.addEventListener('mouseup',onMouseUp)
 owner.addEventListener('mousedown',onMouseDown,true)
 owner.addEventListener('click',onClick,true)
 owner.addEventListener('keydown',onKeyDown,true)
 return()=>{owner.removeEventListener('mouseup',onMouseUp);owner.removeEventListener('mousedown',onMouseDown,true);owner.removeEventListener('click',onClick,true);owner.removeEventListener('keydown',onKeyDown,true)}
}
