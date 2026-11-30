import { useTranslation, usePreferences } from '../i18n'
import { createReactBlockSpec } from '@blocknote/react'
import { useEffect, useRef, useState } from 'react'
import { createPortal } from 'react-dom'
import katex from 'katex'
import 'katex/dist/katex.min.css'

const createFormula=createReactBlockSpec({type:'formula',propSchema:{latex:{default:''}},content:'none'}, {
 render:function FormulaRender({block,editor}){
  const t=useTranslation(),{language}=usePreferences()
  const [editing,setEditing]=useState(false)
  const [position,setPosition]=useState<{left:number;top:number;width:number}|null>(null)
  const container=useRef<HTMLDivElement>(null),popover=useRef<HTMLDivElement>(null)
  useEffect(()=>{
   if(!editing)return
   const move=()=>{const rect=container.current?.getBoundingClientRect();if(rect)setPosition({left:rect.left,top:Math.max(8,Math.min(rect.top,window.innerHeight-160)),width:rect.width})}
   const outside=(event:PointerEvent)=>{const target=event.target as Node;if(!popover.current?.contains(target)&&!container.current?.contains(target))setEditing(false)}
   move();window.addEventListener('resize',move);window.addEventListener('scroll',move,true);document.addEventListener('pointerdown',outside)
   return()=>{window.removeEventListener('resize',move);window.removeEventListener('scroll',move,true);document.removeEventListener('pointerdown',outside)}
  },[editing])
  let html='',error=''
  if(block.props.latex.trim())try{html=katex.renderToString(block.props.latex,{displayMode:true,throwOnError:true,trust:false})}catch(e){error=e instanceof Error?e.message:String(e)}
  return <div ref={container} className="formula-block" data-latex={block.props.latex} contentEditable={false}>
   {block.props.latex.trim()?<button type="button" className="formula-display" aria-label={t('编辑公式')} title={t('编辑公式')} onClick={()=>setEditing(true)}>{error?<span className="formula-invalid">{language==='en'?'Invalid formula, click to edit: ':'公式错误，点击编辑：'}{block.props.latex}</span>:<span dangerouslySetInnerHTML={{__html:html}}/>}</button>:<button type="button" className="formula-placeholder" onClick={()=>setEditing(true)}><span aria-hidden="true">∑</span> {t('添加TeX公式')}</button>}
   {editing&&position&&createPortal(<div ref={popover} className="formula-block is-editing formula-popover" style={{left:position.left,top:position.top,width:position.width}}>
    <div className="formula-editor"><textarea aria-label={t('公式 LaTeX')} autoFocus rows={2} value={block.props.latex} onFocus={e=>e.currentTarget.select()} onBlur={e=>{if(!popover.current?.contains(e.relatedTarget as Node|null))setEditing(false)}} onPaste={e=>e.stopPropagation()} onKeyUp={e=>e.stopPropagation()} onChange={e=>editor.updateBlock(block,{type:'formula',props:{latex:e.target.value}})} onKeyDown={e=>{e.stopPropagation();if(!e.nativeEvent.isComposing&&(e.key==='Escape'||(e.key==='Enter'&&!e.shiftKey))){e.preventDefault();setEditing(false)}}} placeholder={language==='en'?'e.g. q=k\\cdot v':'例如 q=k\\cdot v'}/></div>
    {error?<p role="alert">{language==='en'?'Invalid formula: ':'公式错误：'}{error}</p>:html&&<div aria-label={t('公式预览')} dangerouslySetInnerHTML={{__html:html}}/>}
   </div>,document.body)}
  </div>
 },
 toExternalHTML:({block})=><pre>{`$$\n${block.props.latex}\n$$`}</pre>
})
export const formulaBlock=createFormula()
