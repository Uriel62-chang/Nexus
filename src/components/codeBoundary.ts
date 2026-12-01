import { TextSelection } from 'prosemirror-state'
import { closeHistory } from 'prosemirror-history'
import { SuggestionMenu } from '@blocknote/core/extensions'
import type { editorSchema } from './referenceSchema'

/** A deliberate boundary stop before navigating into or deleting a code block. */
export function installCodeBoundary(editor:typeof editorSchema.BlockNoteEditor):()=>void {
 const view=editor.prosemirrorView,owner=view.dom.ownerDocument
 let boundary:{id:string;origin:'code'|'paragraph';doc:typeof view.state.doc;selection:TextSelection;marker:HTMLElement}|undefined
 const clear=()=>{if(!boundary)return;boundary.marker.remove();boundary=undefined;view.dom.classList.remove('nexus-code-boundary-active')}
 const position=()=>{if(!boundary)return;const block=view.dom.querySelector<HTMLElement>(`[data-node-type="blockOuter"][data-id="${CSS.escape(boundary.id)}"] > [data-node-type="blockContainer"] > [data-content-type="codeBlock"]`);if(!block){clear();return}const rect=block.getBoundingClientRect(),container=view.dom.closest('main')?.getBoundingClientRect();const visible=!container || (rect.bottom>container.top && rect.bottom<container.bottom);boundary.marker.hidden=!visible;boundary.marker.style.left=`${rect.right+3}px`;boundary.marker.style.top=`${rect.bottom-16}px`}
 const start=(id:string,origin:'code'|'paragraph')=>{const selection=view.state.selection;if(!(selection instanceof TextSelection)||!selection.empty)return;clear();const marker=owner.createElement('div');marker.className='nexus-code-boundary-marker';marker.setAttribute('aria-hidden','true');owner.body.append(marker);boundary={id,origin,doc:view.state.doc,selection,marker};view.dom.classList.add('nexus-code-boundary-active');position()}
 const moveOutside=(id:string,origin:'code'|'paragraph')=>{
  if(origin==='paragraph'){view.focus();return}
  const block=editor.getBlock(id);if(!block || block.type!=='codeBlock')return
  editor.setTextCursorPosition(id,'end')
  const next=editor.getTextCursorPosition().nextBlock
  const target=next?.type==='paragraph'?next:editor.insertBlocks([{type:'paragraph'}],id,'after')[0]
  editor.setTextCursorPosition(target,'start');view.focus()
 }
 const onKeyDown=(event:KeyboardEvent)=>{
  if(event.isComposing || view.composing || !(event.target instanceof Element) || event.target.closest('input,textarea,select,button')){clear();return}
  if(boundary){
   if(boundary.doc!==view.state.doc || !boundary.selection.eq(view.state.selection)){clear();return}
   if(['Control','Meta','Shift','Alt'].includes(event.key))return
   if(((event.ctrlKey || event.metaKey) && !event.altKey && event.key.toLowerCase()==='v') || (event.shiftKey && event.key==='Insert')){const {id,origin}=boundary;clear();moveOutside(id,origin);return}
   if(!event.ctrlKey && !event.metaKey && !event.altKey && event.key==='Enter' && boundary.origin==='code'){const {id,origin}=boundary;event.preventDefault();event.stopImmediatePropagation();clear();moveOutside(id,origin);return}
   if(!event.ctrlKey && !event.metaKey && !event.altKey && event.key.length===1){const {id,origin}=boundary;clear();moveOutside(id,origin);return}
   if(event.ctrlKey || event.metaKey || event.altKey || event.shiftKey){clear();return}
   const {id,origin}=boundary
   if(event.key==='Backspace' || event.key==='Delete'){event.preventDefault();event.stopImmediatePropagation();if(event.repeat)return;clear();if(editor.getBlock(id)){view.dispatch(closeHistory(view.state.tr));editor.removeBlocks([id]);view.focus()}return}
   if(event.key==='ArrowUp'||event.key==='ArrowLeft'){event.preventDefault();event.stopImmediatePropagation();clear();if(editor.getBlock(id)){editor.setTextCursorPosition(id,'end');view.focus()}return}
   if(event.key==='ArrowDown'||event.key==='ArrowRight'){event.preventDefault();event.stopImmediatePropagation();clear();moveOutside(id,origin);return}
   if(event.key==='Escape'){event.preventDefault();event.stopImmediatePropagation();clear();view.focus();return}
   clear();return
  }
  if(event.repeat || event.ctrlKey || event.metaKey || event.altKey || event.shiftKey || !['Backspace','ArrowUp','ArrowLeft','ArrowDown','ArrowRight'].includes(event.key) || editor.getExtension(SuggestionMenu)?.shown())return
  const domSelection=owner.getSelection()
  if(!domSelection?.isCollapsed || !domSelection.anchorNode || !view.dom.contains(domSelection.anchorNode))return
  try{const pos=view.posAtDOM(domSelection.anchorNode,domSelection.anchorOffset);const current=TextSelection.create(view.state.doc,pos);if(!current.eq(view.state.selection))view.dispatch(view.state.tr.setSelection(current))}catch{return}
  const selection=view.state.selection
  if(!(selection instanceof TextSelection) || !selection.empty)return
  const {block,prevBlock}=editor.getTextCursorPosition()
  if(block.type==='paragraph' && prevBlock?.type==='codeBlock'){
   if(event.key==='ArrowUp' ? !view.endOfTextblock('up') : (event.key!=='Backspace' && event.key!=='ArrowLeft') || selection.$head.parentOffset!==0)return
   event.preventDefault();event.stopImmediatePropagation();start(prevBlock.id,'paragraph');return
  }
  if(block.type==='codeBlock' && (event.key==='ArrowRight'||event.key==='ArrowDown') && selection.$head.parentOffset===selection.$head.parent.content.size){event.preventDefault();event.stopImmediatePropagation();start(block.id,'code')}
 }
 const onBeforeInput=(event:InputEvent)=>{if(!boundary || !event.inputType.startsWith('insert') || event.isComposing)return;const {id,origin}=boundary;clear();moveOutside(id,origin)}
 const onCompositionStart=()=>{if(!boundary)return;const {id,origin}=boundary;clear();moveOutside(id,origin)}
 const onSelectionChange=()=>{if(boundary && (!boundary.selection.eq(view.state.selection) || boundary.doc!==view.state.doc))clear()}
 const onPointerDown=(event:MouseEvent)=>{
  clear()
  if(event.button!==0 || event.shiftKey || event.ctrlKey || event.altKey || event.metaKey || view.composing || !editor.isEditable || !(event.target instanceof Element) || event.target.closest('button,input,textarea,select,a,[contenteditable="false"]') || !view.dom.closest('main')?.contains(event.target))return
  const blocks=view.dom.querySelectorAll<HTMLElement>('[data-content-type="codeBlock"]')
  for(const element of blocks){const rect=element.getBoundingClientRect();if(event.clientX<rect.right-6 || event.clientX>rect.right+12 || event.clientY<rect.top || event.clientY>rect.bottom)continue;const id=element.closest<HTMLElement>('[data-node-type="blockContainer"]')?.dataset.id;if(!id)continue;event.preventDefault();event.stopImmediatePropagation();editor.setTextCursorPosition(id,'end');view.focus();start(id,'code');return}
 }
 const onFocusOut=(event:FocusEvent)=>{if(boundary && (!(event.relatedTarget instanceof Node) || !view.dom.contains(event.relatedTarget)))clear()}
 view.dom.addEventListener('keydown',onKeyDown,true);view.dom.addEventListener('beforeinput',onBeforeInput,true);view.dom.addEventListener('compositionstart',onCompositionStart,true);view.dom.addEventListener('focusout',onFocusOut);owner.addEventListener('selectionchange',onSelectionChange);owner.addEventListener('mousedown',onPointerDown,true);owner.defaultView?.addEventListener('resize',position);owner.addEventListener('scroll',position,true)
 return()=>{clear();view.dom.removeEventListener('keydown',onKeyDown,true);view.dom.removeEventListener('beforeinput',onBeforeInput,true);view.dom.removeEventListener('compositionstart',onCompositionStart,true);view.dom.removeEventListener('focusout',onFocusOut);owner.removeEventListener('selectionchange',onSelectionChange);owner.removeEventListener('mousedown',onPointerDown,true);owner.defaultView?.removeEventListener('resize',position);owner.removeEventListener('scroll',position,true)}
}
