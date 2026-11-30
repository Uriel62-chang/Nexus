import { useTranslation } from '../i18n'
import { createReactInlineContentSpec } from '@blocknote/react'
import { createExtension } from '@blocknote/core'
import { InputRule, inputRules } from '@handlewithcare/prosemirror-inputrules'
import { useState } from 'react'
import katex from 'katex'

export function validInlineMath(latex:string):boolean {
 if(!latex || /^\s|\s$/.test(latex) || /[\n$]/.test(latex))return false
 try{katex.renderToString(latex,{displayMode:false,throwOnError:true,trust:false});return true}catch{return false}
}
export const inlineMath=createReactInlineContentSpec({type:'inlineMath',propSchema:{latex:{default:''}},content:'none'}, {
 render:function InlineMath({inlineContent,updateInlineContent}){
  const t=useTranslation()
  const [editing,setEditing]=useState(false), latex=inlineContent.props.latex
  let html='',error=false
  try{html=katex.renderToString(latex,{displayMode:false,throwOnError:true,trust:false})}catch{error=true}
  return <span className="inline-math" contentEditable={false}>{editing?<input aria-label={t('行内公式 LaTeX')} autoFocus value={latex} onChange={e=>updateInlineContent({type:'inlineMath',props:{latex:e.target.value}})} onBlur={()=>setEditing(false)} onKeyDown={e=>{if(!e.nativeEvent.isComposing&&(e.key==='Enter'||e.key==='Escape')){e.preventDefault();e.stopPropagation();setEditing(false)}}}/>:<button type="button" className="inline-math-display" aria-label={t('编辑行内公式')} title={t('编辑行内公式')} onClick={()=>setEditing(true)}>{error?<span className="formula-invalid">{`$${latex}$`}</span>:<span dangerouslySetInnerHTML={{__html:html}}/>}</button>}</span>
 },
 toExternalHTML:({inlineContent})=><span>{`$${inlineContent.props.latex}$`}</span>
})

export const inlineMathInput=createExtension({key:'inlineMathInput',prosemirrorPlugins:[inputRules({rules:[new InputRule(/(^|[^\\$])\$([^\s$](?:[^$\n]*?[^\s$])?)\$$/,(state,match,start,end)=>{
 const latex=match[2]
 if(!validInlineMath(latex))return null
 const type=state.schema.nodes.inlineMath
 return type?state.tr.replaceWith(start+match[1].length,end,type.create({latex})):null
},{inCode:false,inCodeMark:false})]})]})

/** Protect inline math while Markdown is parsed; fenced and inline code remain literal. */
export function markInlineMath(markdown:string):{markdown:string; formulas:Map<string,{latex?:string;raw:string}>} {
 const formulas=new Map<string,{latex?:string;raw:string}>();let fence:{char:string;length:number}|undefined
 const lines=markdown.split('\n').map(line=>{
  const marker=/^ {0,3}(`{3,}|~{3,})/.exec(line)
  if(marker){const f=marker[1];if(!fence)fence={char:f[0],length:f.length};else if(f[0]===fence.char&&f.length>=fence.length&&/^ {0,3}(`+|~+)\s*$/.test(line))fence=undefined;return line}
  if(fence||/^(?: {4}|\t)/.test(line))return line
  let result='',i=0,code=0
  while(i<line.length){
   if(line[i]==='\\'&&i+1<line.length){result+=line.slice(i,i+2);i+=2;continue}
   if(line[i]==='`'){let n=1;while(line[i+n]==='`')n++;if(code===0)code=n;else if(code===n)code=0;result+=line.slice(i,i+n);i+=n;continue}
   if(!code&&line[i]==='$'&&line[i+1]!=='$'&&line[i-1]!=='$'){
    let j=i+1;while(j<line.length){if(line[j]==='\\'&&j+1<line.length){j+=2;continue}if(line[j]==='$')break;j++}
    const latex=line.slice(i+1,j)
    if(j<line.length&&line[j+1]!=='$'&&latex&&!/^\s|\s$/.test(latex)){const token=`NexusInlineMath${crypto.randomUUID().replace(/-/g,'')}Token`;formulas.set(token,{latex:validInlineMath(latex)?latex:undefined,raw:`$${latex}$`});result+=token;i=j+1;continue}
   }
   result+=line[i++]
  }
  return result
 })
 return {markdown:lines.join('\n'),formulas}
}

/** Replace protected tokens only inside parsed text, preserving its styles and structure. */
export function restoreInlineMath(value:unknown,formulas:Map<string,{latex?:string;raw:string}>):{value:unknown;found:number}{
 let found=0
 function walk(node:unknown):unknown {
  if(Array.isArray(node))return node.flatMap(item=>{
   if(item&&typeof item==='object'&&(item as {type?:unknown}).type==='text'&&typeof (item as {text?:unknown}).text==='string'){
    const text=(item as {text:string}).text;const parts:unknown[]=[];let pos=0
    for(const match of text.matchAll(/NexusInlineMath[0-9a-f]{32}Token/g)){const formula=formulas.get(match[0]);if(!formula)continue;const index=match.index;if(index>pos)parts.push({...item as object,text:text.slice(pos,index)});parts.push(formula.latex?{type:'inlineMath',props:{latex:formula.latex}}:{...item as object,text:formula.raw});found++;pos=index+match[0].length}
    if(pos){if(pos<text.length)parts.push({...item as object,text:text.slice(pos)});return parts}
   }
   return [walk(item)]
  })
  if(node&&typeof node==='object')return Object.fromEntries(Object.entries(node).map(([key,val])=>[key,walk(val)]))
  return node
 }
 return {value:walk(value),found}
}
