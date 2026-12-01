import { createCodeBlockSpec } from '@blocknote/core'

export const codeLanguages: Record<string, {name:string; aliases?:string[]}> = {
 text:{name:'纯文本 / Plain text',aliases:['txt','plaintext']}, javascript:{name:'JavaScript',aliases:['js']}, typescript:{name:'TypeScript',aliases:['ts']}, python:{name:'Python',aliases:['py']}, java:{name:'Java'}, c:{name:'C'}, cpp:{name:'C++',aliases:['c++']}, csharp:{name:'C#',aliases:['cs','c#']}, sql:{name:'SQL'}, html:{name:'HTML'}, css:{name:'CSS'}, json:{name:'JSON'}, bash:{name:'Bash',aliases:['sh','shell']}, markdown:{name:'Markdown',aliases:['md']}, rust:{name:'Rust',aliases:['rs']}, go:{name:'Go'}, xml:{name:'XML'}, yaml:{name:'YAML',aliases:['yml']}, mermaid:{name:'Mermaid'}
}
const base=createCodeBlockSpec({supportedLanguages:codeLanguages})
export const codeBlock={...base,implementation:{...base.implementation,meta:{...base.implementation.meta,highlight:(block:{props:Record<string,string|number|boolean>})=>{const value=String(block.props.language??'').toLowerCase();return Object.entries(codeLanguages).find(([id,option])=>id===value || option.aliases?.includes(value))?.[0]}},render(block:Parameters<NonNullable<typeof base.implementation.render>>[0],editor:Parameters<NonNullable<typeof base.implementation.render>>[1]){
 const language=block.props.language
 // Preserve unknown language labels from older documents and imported Markdown.
 const supportedLanguages=language in codeLanguages?codeLanguages:{...codeLanguages,[language]:{name:language}}
 const render=createCodeBlockSpec({supportedLanguages}).implementation.render!
 const result=Reflect.apply(render,this,[block,editor])
 const select=result.dom.querySelector('select')
 select?.setAttribute('aria-label','代码语言 / Code language')
 // Prevent ProseMirror from reclaiming focus before the native menu opens.
 const stopMouseDown=(event:MouseEvent)=>event.stopPropagation()
 select?.addEventListener('mousedown',stopMouseDown)
 const destroy=result.destroy
 return {...result,destroy:()=>{select?.removeEventListener('mousedown',stopMouseDown);destroy?.()}}
}}}

export function detectPastedLanguage(text:string):Promise<string|undefined>{
 if(text.length<40 || text.length>50000)return Promise.resolve(undefined)
 return import('highlight.js/lib/common').then(({default:hljs})=>{
  const result=hljs.highlightAuto(text,['javascript','typescript','python','java','c','cpp','csharp','sql','xml','css','json','bash','markdown','rust','go','yaml'])
  if(result.relevance<5 || result.relevance-(result.secondBest?.relevance??0)<2)return undefined
  const language=result.language==='xml' && /<\/?html\b/i.test(text)?'html':result.language
  return language && language in codeLanguages?language:undefined
 }).catch(()=>undefined)
}
