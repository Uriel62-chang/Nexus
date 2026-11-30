import { createExtension } from '@blocknote/core'
import katex from 'katex'

/** Only complete, non-empty and valid display math is converted. */
export function parseDisplayMath(text:string):string | undefined {
 const match=/^\$\$([\s\S]*?)\$\$$/.exec(text.replace(/\r\n?/g,'\n'))
 const latex=match?.[1].trim()
 if(!latex || latex.includes('$$'))return undefined
 try{katex.renderToString(latex,{displayMode:true,throwOnError:true,trust:false});return latex}catch{return undefined}
}

export const displayMathInput=createExtension({
 key:'displayMathInput',
 inputRules:[{find:/^\$\$[\s\S]+\$\$$/,replace:({match,editor})=>{
  const view=editor.prosemirrorView,selection=view.state.selection,block=editor.getTextCursorPosition().block
  if(view.composing || !selection.empty || block.type!=='paragraph' || selection.$from.parentOffset!==selection.$from.parent.content.size)return undefined
  // Converting a formatted or mixed-content paragraph would discard its formatting.
  if(!Array.isArray(block.content) || block.content.some((item:{type:string;styles?:Record<string,unknown>})=>item.type!=='text'||Object.keys(item.styles??{}).length>0))return undefined
  const latex=parseDisplayMath(match[0])
  return latex?{type:'formula',props:{latex}}:undefined
 }}]
})

/** Replace standalone display-math sections with unique Markdown paragraphs before parsing.
 * Fenced and indented code is left untouched. */
export function markDisplayMath(markdown:string):{markdown:string; formulas:Map<string,{latex?:string;raw:string}>} {
 const lines=markdown.replace(/\r\n?/g,'\n').split('\n'), output:string[]=[], formulas=new Map<string,{latex?:string;raw:string}>()
 let fence:{char:string;length:number}|undefined
 for(let i=0;i<lines.length;i++){
  const line=lines[i], marker=/^ {0,3}(`{3,}|~{3,})/.exec(line)
  if(marker){const value=marker[1];if(!fence)fence={char:value[0],length:value.length};else if(value[0]===fence.char && value.length>=fence.length && /^ {0,3}(`+|~+)\s*$/.test(line))fence=undefined;output.push(line);continue}
  if(fence || /^(?: {4}|\t)/.test(line)){output.push(line);continue}
  let end=i, candidate=line.trim()
  if(candidate==='$$'){
   end=i+1
   while(end<lines.length && lines[end].trim()!=='$$')end++
   if(end===lines.length){output.push(line);continue}
   candidate=lines.slice(i,end+1).join('\n').trim()
  }
  const latex=parseDisplayMath(candidate)
  if(latex || /^\$\$[\s\S]*\$\$$/.test(candidate)){const token=`NexusDisplayMath${crypto.randomUUID().replace(/-/g,'')}Token`;formulas.set(token,{latex,raw:candidate});output.push('',token,'');i=end}else output.push(line)
 }
 return {markdown:output.join('\n'),formulas}
}
