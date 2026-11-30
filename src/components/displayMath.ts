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
