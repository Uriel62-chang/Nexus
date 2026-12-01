import { TextSelection } from 'prosemirror-state'
import { closeHistory } from 'prosemirror-history'
import { SuggestionMenu } from '@blocknote/core/extensions'
import type { editorSchema } from './referenceSchema'

/** A deliberate boundary stop before navigating into or deleting a code block. */
export function installCodeBoundary(editor:typeof editorSchema.BlockNoteEditor):()=>void {
 const view=editor.prosemirrorView,owner=view.dom.ownerDocument
 let boundary:{id:string;doc:typeof view.state.doc;selection:TextSelection;marker:HTMLElement}|undefined
 const clear=()=>{if(!boundary)return;boundary.marker.remove();boundary=undefined;view.dom.classList.remove('nexus-code-boundary-active')}
 const position=()=>{if(!boundary)return;const block=view.dom.querySelector<HTMLElement>(`[data-node-type="blockOuter"][data-id="${CSS.escape(boundary.id)}"] > [data-node-type="blockContainer"] > [data-content-type="codeBlock"]`);if(!block){clear();return}const rect=block.getBoundingClientRect(),container=view.dom.closest('main')?.getBoundingClientRect();const visible=!container || (rect.bottom>container.top && rect.bottom<container.bottom);boundary.marker.hidden=!visible;boundary.marker.style.left=`${rect.right-7}px`;boundary.marker.style.top=`${rect.bottom-21}px`}
 const onKeyDown=(event:KeyboardEvent)=>{
  if(event.isComposing || view.composing || !(event.target instanceof Element) || event.target.closest('input,textarea,select,button')){clear();return}
  if(boundary){
   if(boundary.doc!==view.state.doc || !boundary.selection.eq(view.state.selection)){clear();return}
   if(event.ctrlKey || event.metaKey || event.altKey || event.shiftKey){clear();return}
   const id=boundary.id
   if(event.key==='Backspace' || event.key==='Delete'){event.preventDefault();event.stopImmediatePropagation();if(event.repeat)return;clear();if(editor.getBlock(id)){view.dispatch(closeHistory(view.state.tr));editor.removeBlocks([id]);view.focus()}return}
   if(event.key==='ArrowUp'||event.key==='ArrowLeft'){event.preventDefault();event.stopImmediatePropagation();clear();if(editor.getBlock(id)){editor.setTextCursorPosition(id,'end');view.focus()}return}
   if(event.key==='ArrowDown'||event.key==='ArrowRight'||event.key==='Escape'){event.preventDefault();event.stopImmediatePropagation();clear();view.focus();return}
   clear();return
  }
  if(event.repeat || event.ctrlKey || event.metaKey || event.altKey || event.shiftKey || !['Backspace','ArrowUp'].includes(event.key) || editor.getExtension(SuggestionMenu)?.shown())return
  const domSelection=owner.getSelection()
  if(!domSelection?.isCollapsed || !domSelection.anchorNode || !view.dom.contains(domSelection.anchorNode))return
  try{const pos=view.posAtDOM(domSelection.anchorNode,domSelection.anchorOffset);const current=TextSelection.create(view.state.doc,pos);if(!current.eq(view.state.selection))view.dispatch(view.state.tr.setSelection(current))}catch{return}
  const selection=view.state.selection
  if(!(selection instanceof TextSelection) || !selection.empty)return
  const {block,prevBlock}=editor.getTextCursorPosition()
  if(block.type!=='paragraph' || !prevBlock || prevBlock.type!=='codeBlock')return
  if(event.key==='Backspace' ? selection.$head.parentOffset!==0 : !view.endOfTextblock('up'))return
  event.preventDefault();event.stopImmediatePropagation()
  const marker=owner.createElement('div');marker.className='nexus-code-boundary-marker';marker.setAttribute('aria-hidden','true');owner.body.append(marker)
  boundary={id:prevBlock.id,doc:view.state.doc,selection,marker};view.dom.classList.add('nexus-code-boundary-active');position()
 }
 const onSelectionChange=()=>{if(boundary && (!boundary.selection.eq(view.state.selection) || boundary.doc!==view.state.doc))clear()}
 const onPointerDown=()=>clear()
 const onFocusOut=(event:FocusEvent)=>{if(boundary && (!(event.relatedTarget instanceof Node) || !view.dom.contains(event.relatedTarget)))clear()}
 view.dom.addEventListener('keydown',onKeyDown,true);view.dom.addEventListener('focusout',onFocusOut);owner.addEventListener('selectionchange',onSelectionChange);owner.addEventListener('mousedown',onPointerDown,true);owner.defaultView?.addEventListener('resize',position);owner.addEventListener('scroll',position,true)
 return()=>{clear();view.dom.removeEventListener('keydown',onKeyDown,true);view.dom.removeEventListener('focusout',onFocusOut);owner.removeEventListener('selectionchange',onSelectionChange);owner.removeEventListener('mousedown',onPointerDown,true);owner.defaultView?.removeEventListener('resize',position);owner.removeEventListener('scroll',position,true)}
}
