import { createReactBlockSpec } from '@blocknote/react'
import { useEffect, useRef, useState } from 'react'
import katex from 'katex'
import 'katex/dist/katex.min.css'

const createFormula=createReactBlockSpec({type:'formula',propSchema:{latex:{default:''}},content:'none'}, {
 render:function FormulaRender({block,editor}){
  const [editing,setEditing]=useState(false)
  const container=useRef<HTMLDivElement>(null)
  // Keep BlockNote's block selection/blur handler away from the embedded controls.
  useEffect(()=>{const element=container.current;if(!element)return;const stop=(event:MouseEvent)=>event.stopPropagation();element.addEventListener('mousedown',stop);return()=>element.removeEventListener('mousedown',stop)},[])
  let html='',error=''
  if(block.props.latex.trim())try{html=katex.renderToString(block.props.latex,{displayMode:true,throwOnError:true,trust:false})}catch(e){error=e instanceof Error?e.message:String(e)}
  return <div ref={container} className={'formula-block'+(editing?' is-editing':'')} data-latex={block.props.latex} contentEditable={false} onBlur={e=>{if(!e.currentTarget.contains(e.relatedTarget as Node|null))setEditing(false)}}>
   {editing?<>
    <div className="formula-editor"><textarea id={`formula-${block.id}`} aria-label="公式 LaTeX" autoFocus rows={2} value={block.props.latex} onFocus={e=>e.currentTarget.select()} onPaste={e=>e.stopPropagation()} onKeyUp={e=>e.stopPropagation()} onChange={e=>editor.updateBlock(block,{type:'formula',props:{latex:e.target.value}})} onKeyDown={e=>{e.stopPropagation();if(!e.nativeEvent.isComposing&&(e.key==='Escape'||(e.key==='Enter'&&!e.shiftKey))){e.preventDefault();setEditing(false)}}} placeholder="例如 q=k\cdot v"/></div>
    {error?<p role="alert">公式错误：{error}</p>:html&&<div aria-label="公式预览" dangerouslySetInnerHTML={{__html:html}}/>}
   </>:block.props.latex.trim()?<button type="button" className="formula-display" aria-label="编辑公式" title="点击编辑公式" onClick={()=>setEditing(true)}>{error?<span className="formula-invalid">公式错误，点击编辑：{block.props.latex}</span>:<span dangerouslySetInnerHTML={{__html:html}}/>}</button>:<button type="button" className="formula-placeholder" onClick={()=>setEditing(true)}><span aria-hidden="true">∑</span> 添加 LaTeX 公式</button>}
  </div>
 },
 toExternalHTML:({block})=><pre>{`$$\n${block.props.latex}\n$$`}</pre>
})
export const formulaBlock=createFormula()
