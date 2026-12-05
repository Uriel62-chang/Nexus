import { TextSelection } from 'prosemirror-state'
import type { editorSchema } from './referenceSchema'

/** Remove a leading blank paragraph without converting the following heading. */
export function installLeadingEmptyParagraphBackspace(editor:typeof editorSchema.BlockNoteEditor):()=>void {
 const view=editor.prosemirrorView
 const onKeyDown=(event:KeyboardEvent)=>{
  if(event.key!=='Backspace'||event.ctrlKey||event.metaKey||event.altKey||event.shiftKey||event.isComposing||view.composing||!editor.isEditable||!(event.target instanceof Element)||event.target.closest('input,textarea,select,button'))return
  const selection=view.state.selection
  if(!(selection instanceof TextSelection)||!selection.empty||selection.$head.parentOffset!==0)return
  const {block,prevBlock,nextBlock}=editor.getTextCursorPosition()
  const blank=block.type==='paragraph'?block:prevBlock
  const heading=block.type==='heading'?block:nextBlock
  if(!blank||blank.id!==editor.document[0]?.id||blank.type!=='paragraph'||!Array.isArray(blank.content)||blank.content.length!==0||blank.children.length!==0||!heading||heading.type!=='heading')return
  event.preventDefault();event.stopImmediatePropagation()
  editor.transact(()=>{editor.removeBlocks([blank.id]);editor.setTextCursorPosition(heading.id,'start')})
  view.focus()
 }
 view.dom.addEventListener('keydown',onKeyDown,true)
 return()=>view.dom.removeEventListener('keydown',onKeyDown,true)
}
