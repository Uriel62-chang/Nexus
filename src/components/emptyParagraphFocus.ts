import type { editorSchema } from './referenceSchema'

/** Explicitly place the caret when clicking an empty real paragraph. */
export function installEmptyParagraphFocus(editor:typeof editorSchema.BlockNoteEditor):()=>void {
 const view=editor.prosemirrorView
 const onMouseDown=(event:MouseEvent)=>{
  if(event.button!==0 || event.detail!==1 || event.shiftKey || event.ctrlKey || event.altKey || event.metaKey || view.composing || !editor.isEditable || !(event.target instanceof Element))return
  const paragraph=event.target.closest<HTMLElement>('.bn-block-content[data-content-type="paragraph"]')
  if(!paragraph || !view.dom.contains(paragraph))return
  const container=paragraph.closest<HTMLElement>('[data-node-type="blockContainer"]'),id=container?.dataset.id
  if(!id)return
  const block=editor.getBlock(id)
  if(!block || block.type!=='paragraph' || !Array.isArray(block.content) || block.content.length!==0)return
  event.preventDefault();event.stopPropagation();editor.setTextCursorPosition(id,'start');view.focus()
 }
 view.dom.addEventListener('mousedown',onMouseDown,true)
 return()=>view.dom.removeEventListener('mousedown',onMouseDown,true)
}
