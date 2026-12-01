import { TextSelection } from 'prosemirror-state'
import type { editorSchema } from './referenceSchema'

/** Keep code indentation as text; never affect ordinary blocks or IME composition. */
export function installCodeIndentation(editor:typeof editorSchema.BlockNoteEditor):()=>void {
 const view=editor.prosemirrorView
 const onKeyDown=(event:KeyboardEvent)=>{
  if(view.composing || event.isComposing || event.ctrlKey || event.metaKey || event.altKey || !(event.target instanceof Element) || event.target.closest('input,select,button,textarea'))return
  if(event.key!=='Tab' && event.key!=='Enter')return
  const {selection}=view.state
  if(!(selection instanceof TextSelection) || !selection.$from.sameParent(selection.$to) || !selection.$from.parent.type.spec.code || editor.getTextCursorPosition().block.type!=='codeBlock')return
  const text=selection.$from.parent.textContent,start=selection.$from.start(),from=selection.from-start,to=selection.to-start
  if(event.key==='Enter'){
   if(event.shiftKey || !selection.empty)return
   const line=text.slice(from===0?0:text.lastIndexOf('\n',from-1)+1,from),indent=/^[\t ]*/.exec(line)?.[0]??''
   if(!indent || line.trim()==='')return
   event.preventDefault();event.stopPropagation();view.dispatch(view.state.tr.insertText('\n'+indent,selection.from,selection.to).scrollIntoView());return
  }
  event.preventDefault();event.stopPropagation()
  const tr=view.state.tr
  if(selection.empty && !event.shiftKey){view.dispatch(tr.insertText('    ',selection.from,selection.to).scrollIntoView());return}
  const first=from===0?0:text.lastIndexOf('\n',from-1)+1,last=selection.empty?from:(to>from && text[to-1]==='\n'?to-1:to)
  const starts=[first];for(let i=first;i<last;i++)if(text[i]==='\n')starts.push(i+1)
  for(const offset of starts.reverse()){
   if(event.shiftKey){const leading=/^(?:\t| {1,4})/.exec(text.slice(offset))?.[0]??'';if(leading)tr.delete(start+offset,start+offset+leading.length)}
   else tr.insertText('    ',start+offset)
  }
  if(tr.docChanged){tr.setSelection(TextSelection.create(tr.doc,tr.mapping.map(selection.anchor),tr.mapping.map(selection.head)));view.dispatch(tr.scrollIntoView())}
 }
 view.dom.addEventListener('keydown',onKeyDown,true)
 return()=>view.dom.removeEventListener('keydown',onKeyDown,true)
}
