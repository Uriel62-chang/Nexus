import { TextSelection } from 'prosemirror-state'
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
 const onMouseUp=(event:MouseEvent)=>{if(event.target instanceof Node && view.dom.contains(event.target))syncFromDOM()}
 const onMouseDown=(event:MouseEvent)=>{
  if(event.button!==0 || !(event.target instanceof Element))return
  const button=event.target.closest<HTMLElement>('button[data-test]')
  if(!button)return
  const name=button.getAttribute('data-test')??''
  if(button.closest('.bn-formatting-toolbar') && ['bold','italic','underline','strike','colors'].includes(name)){
   if(syncFromDOM())event.preventDefault()
  }else if(button.getAttribute('role')==='menuitem' && /^(text|background)-color-/.test(name)){
   if(!syncFromDOM())restoreSaved()
  }
 }
 const onKeyDown=(event:KeyboardEvent)=>{
  if((event.ctrlKey||event.metaKey)&&!event.altKey&&!event.isComposing&&['b','i','u'].includes(event.key.toLowerCase())&&event.target instanceof Node&&view.dom.contains(event.target))syncFromDOM()
 }
 owner.addEventListener('mouseup',onMouseUp)
 owner.addEventListener('mousedown',onMouseDown,true)
 owner.addEventListener('keydown',onKeyDown,true)
 return()=>{owner.removeEventListener('mouseup',onMouseUp);owner.removeEventListener('mousedown',onMouseDown,true);owner.removeEventListener('keydown',onKeyDown,true)}
}
