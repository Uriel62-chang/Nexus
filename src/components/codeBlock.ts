import { createCodeBlockSpec, plainContentToString } from '@blocknote/core'
import { createLanguageMenu } from './codeLanguageMenu'

export const codeLanguages: Record<string, {name:string; aliases?:string[]}> = {
 text:{name:'Plain Text',aliases:['txt','plaintext']}, javascript:{name:'JavaScript',aliases:['js']}, typescript:{name:'TypeScript',aliases:['ts']}, python:{name:'Python',aliases:['py']}, java:{name:'Java'}, c:{name:'C'}, cpp:{name:'C++',aliases:['c++']}, csharp:{name:'C#',aliases:['cs','c#']}, sql:{name:'SQL'}, html:{name:'HTML'}, css:{name:'CSS'}, json:{name:'JSON'}, bash:{name:'Bash',aliases:['sh','shell']}, markdown:{name:'Markdown',aliases:['md']}, rust:{name:'Rust',aliases:['rs']}, go:{name:'Go'}, xml:{name:'XML'}, yaml:{name:'YAML',aliases:['yml']}, mermaid:{name:'Mermaid'}
}
const collapsedHeaders=new Set<string>()
const base=createCodeBlockSpec({supportedLanguages:codeLanguages})
export const codeBlock={...base,config:{...base.config,propSchema:{...base.config.propSchema,name:{default:''}}},implementation:{...base.implementation,meta:{...base.implementation.meta,highlight:(block:{props:Record<string,string|number|boolean>})=>{const value=String(block.props.language??'').toLowerCase();return Object.entries(codeLanguages).find(([id,option])=>id===value || option.aliases?.includes(value))?.[0]}},render(block:Parameters<NonNullable<typeof base.implementation.render>>[0],editor:Parameters<NonNullable<typeof base.implementation.render>>[1]){
 const language=block.props.language
 // Preserve unknown language labels from older documents and imported Markdown.
 const supportedLanguages=language in codeLanguages?codeLanguages:{...codeLanguages,[language]:{name:language}}
 const render=createCodeBlockSpec({supportedLanguages}).implementation.render!
 const result=Reflect.apply(render,this,[block,editor])
 const select=result.dom.querySelector('select')
 const host=result.dom as HTMLElement
 const oldControls=select?.parentElement
 const header=document.createElement('div');header.className='nexus-code-header';header.contentEditable='false'
 const isEnglish=document.documentElement.lang==='en'
 const name=document.createElement('input');name.className='nexus-code-name';name.type='text';name.placeholder=isEnglish?'Code block name':'代码块名称';name.setAttribute('aria-label','代码块名称 / Code block name');name.value=String((block.props as {name?:string}).name??'')
 const actions=document.createElement('div');actions.className='nexus-code-actions'
 const menu=createLanguageMenu(supportedLanguages,language,isEnglish,id=>{const current=editor.getBlock(block.id);if(current && current.type==='codeBlock'){editor.updateBlock(block.id,{props:{language:id}});editor.focus()}})
 actions.append(menu.button)
 const copy=document.createElement('button');copy.type='button';copy.className='nexus-code-copy';copy.title=isEnglish?'Copy code':'复制代码';copy.setAttribute('aria-label','复制代码 / Copy code');copy.innerHTML='<svg viewBox="0 0 24 24" aria-hidden="true"><rect x="8" y="3" width="12" height="14" rx="2"></rect><path d="M16 17v2a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h3"></path></svg>'
 actions.append(copy);header.append(name,actions);oldControls?.remove();host.prepend(header)
 const toggle=document.createElement('button');toggle.type='button';toggle.className='nexus-code-header-toggle';toggle.contentEditable='false'
 const setCollapsed=(collapsed:boolean)=>{host.classList.toggle('nexus-code-header-collapsed',collapsed);header.hidden=collapsed;toggle.textContent=collapsed?'▾':'▴';toggle.title=collapsed?(isEnglish?'Show header':'展开标题栏'):(isEnglish?'Hide header':'收起标题栏');toggle.setAttribute('aria-label',toggle.title);toggle.setAttribute('aria-expanded',String(!collapsed))}
 const toggleHeader=()=>{const collapsed=!collapsedHeaders.has(block.id);if(collapsed)collapsedHeaders.add(block.id);else collapsedHeaders.delete(block.id);setCollapsed(collapsed);editor.focus()}
 toggle.addEventListener('click',toggleHeader);host.append(toggle);setCollapsed(collapsedHeaders.has(block.id))
 const stopMouseDown=(event:MouseEvent)=>event.stopPropagation()
 header.addEventListener('mousedown',stopMouseDown);toggle.addEventListener('mousedown',stopMouseDown)
 const saveName=()=>{const current=editor.getBlock(block.id);if(current && current.type==='codeBlock' && (current.props as {name?:string}).name!==name.value)editor.updateBlock(block.id,{props:Object.assign({},current.props,{name:name.value})})}
 const nameKey=(event:KeyboardEvent)=>{event.stopPropagation();if(event.isComposing)return;if(event.key==='Enter'){event.preventDefault();name.blur()}else if(event.key==='Escape'){name.value=String((editor.getBlock(block.id)?.props as {name?:string}|undefined)?.name??'');name.blur()}}
 const onNameInput=(event:Event)=>{if(event instanceof InputEvent && event.isComposing)return;const from=name.selectionStart,to=name.selectionEnd;saveName();const replacement=editor.prosemirrorView.dom.querySelector<HTMLInputElement>(`[data-node-type="blockOuter"][data-id="${CSS.escape(block.id)}"] .nexus-code-name`);if(replacement && replacement!==name){replacement.focus();if(from!==null && to!==null)replacement.setSelectionRange(from,to)}}
 name.addEventListener('input',onNameInput);name.addEventListener('compositionend',onNameInput);name.addEventListener('blur',saveName);name.addEventListener('keydown',nameKey)
 let feedbackTimer:ReturnType<typeof setTimeout>|undefined,toast:HTMLElement|undefined
 const showFeedback=(message:string)=>{clearTimeout(feedbackTimer);toast?.remove();toast=document.createElement('div');toast.className='nexus-code-toast';toast.setAttribute('role','status');toast.textContent=message;document.body.append(toast);feedbackTimer=setTimeout(()=>{toast?.remove();toast=undefined},2000)}
 const copyCode=async()=>{const current=editor.getBlock(block.id);if(!current || current.type!=='codeBlock' || !Array.isArray(current.content))return
  const text=plainContentToString(current.content)
  try{
   let copied=false
   if(navigator.clipboard?.writeText){try{await navigator.clipboard.writeText(text);copied=true}catch{/* Try the WebView clipboard fallback. */}}
   if(!copied){const area=document.createElement('textarea');area.value=text;area.style.cssText='position:fixed;left:-10000px;top:0';document.body.append(area);area.select();try{copied=document.execCommand('copy')}finally{area.remove()}}
   if(!copied)throw Error('copy failed')
   showFeedback(isEnglish?'Copied':'已复制')
  }catch{showFeedback(isEnglish?'Copy failed':'复制失败')}
 }
 copy.addEventListener('click',copyCode)
 const destroy=result.destroy
 return {...result,destroy:()=>{header.removeEventListener('mousedown',stopMouseDown);toggle.removeEventListener('mousedown',stopMouseDown);toggle.removeEventListener('click',toggleHeader);menu.destroy();name.removeEventListener('input',onNameInput);name.removeEventListener('compositionend',onNameInput);name.removeEventListener('blur',saveName);name.removeEventListener('keydown',nameKey);copy.removeEventListener('click',copyCode);clearTimeout(feedbackTimer);toast?.remove();destroy?.()}}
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
