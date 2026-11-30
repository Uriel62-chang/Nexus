import { BlockNoteEditor } from '@blocknote/core'
import { strToU8, zipSync } from 'fflate'
import { editorSchema } from '../components/referenceSchema'
import type { Doc } from './db'

type Entry={doc:Doc;path:string}
function safeName(title:string){let name=Array.from(title,c=>c.charCodeAt(0)<32?'_':c).join('').replace(/[\\/:*?"<>|]/g,'_').replace(/[. ]+$/g,'').trim().slice(0,80).replace(/[. ]+$/g,'');if(!name||name==='.'||name==='..')name='未命名';if(/^(con|prn|aux|nul|com[1-9]|lpt[1-9])(?:\.|$)/i.test(name))name='_'+name;return name}
function relativePath(from:string,to:string){const a=from.split('/').slice(0,-1),b=to.split('/');while(a.length&&b.length&&a[0]===b[0]){a.shift();b.shift()}return [...a.map(()=> '..'),...b].map(part=>part==='..'?part:encodeURIComponent(part)).join('/')}
function pathsForChildren(root:Doc,docs:Doc[]){const active=docs.filter(d=>!d.deletedAt),entries:Entry[]=[],rootDir=safeName(root.title||'未命名');const visited=new Set([root.id]);
 const visit=(parent:string,dir:string,reserved:string[])=>{const used=new Set(reserved.map(name=>name.toLowerCase())),usedNames=new Set<string>();for(const doc of active.filter(d=>d.parentId===parent).sort((a,b)=>a.order-b.order)){if(visited.has(doc.id))throw Error('文档层级存在循环');visited.add(doc.id);const base=safeName(doc.title||'未命名'),hasChildren=active.some(d=>d.parentId===doc.id);let name=base,n=2;const component=()=>hasChildren?name:`${name}.md`;while(used.has(component().toLowerCase())||usedNames.has(name.toLowerCase()))name=`${base} (${n++})`;used.add(component().toLowerCase());usedNames.add(name.toLowerCase());const folder=hasChildren?`${dir}/${name}`:dir;entries.push({doc,path:`${folder}/${name}.md`});if(hasChildren)visit(doc.id,folder,[`${name}.md`])}};visit(root.id,rootDir,['附件']);return {rootDir,entries}}

export async function exportMarkdown(body:unknown[]):Promise<string>{
 const formulas=new Map<string,string>()
 const transform=(value:unknown):unknown=>{if(Array.isArray(value))return value.map(transform);if(!value||typeof value!=='object')return value;const item=value as Record<string,unknown>,props=item.props&&typeof item.props==='object'?item.props as Record<string,unknown>:undefined;if(item.type==='formula'&&typeof props?.latex==='string'){const token=`NexusFormula${crypto.randomUUID().replace(/-/g,'')}Token`;formulas.set(token,props.latex);return {type:'paragraph',content:token,...(item.children?{children:transform(item.children)}:{})}}const result:Record<string,unknown>={};for(const [key,v] of Object.entries(item))result[key]=transform(v);return result}
 const blocks=transform(body);const editor=BlockNoteEditor.create({schema:editorSchema,initialContent:Array.isArray(blocks)&&blocks.length?blocks as never:undefined});let markdown=await editor.blocksToMarkdownLossy(editor.document);for(const [token,latex] of formulas)markdown=markdown.replace(token,()=>`$$\n${latex}\n$$`);return markdown
}

export async function exportChildrenArchive(root:Doc,docs:Doc[]):Promise<Uint8Array>{
 const {rootDir,entries}=pathsForChildren(root,docs);if(!entries.length)throw Error('此文档没有子文档');const paths=new Map(entries.map(e=>[e.doc.id,e.path])),files:Record<string,Uint8Array>={},assets=new Map<string,string>();let assetIndex=0,totalBytes=0
 const process=(value:unknown,currentPath:string):unknown=>{if(Array.isArray(value))return value.map(v=>process(v,currentPath));if(!value||typeof value!=='object')return value;const item=value as Record<string,unknown>,props=item.props&&typeof item.props==='object'?item.props as Record<string,unknown>:undefined
  if(item.type==='docRef'&&props){const label=typeof props.label==='string'?props.label:'文档',target=typeof props.targetId==='string'?paths.get(props.targetId):undefined;return target?{type:'link',href:relativePath(currentPath,target),content:[{type:'text',text:label,styles:{}}]}:{type:'text',text:label,styles:{}}}
  const result:Record<string,unknown>={};for(const [key,v] of Object.entries(item))result[key]=process(v,currentPath)
  if(item.type==='image'&&props&&typeof props.url==='string'&&props.url.startsWith('data:')){let asset=assets.get(props.url);if(!asset){const match=/^data:(image\/(?:png|jpeg|gif|webp));base64,([A-Za-z0-9+/=]+)$/.exec(props.url);if(!match)throw Error('图片数据格式无效，无法导出');const binary=atob(match[2]);totalBytes+=binary.length;if(totalBytes>50*1024*1024)throw Error('导出图片总大小超过 50 MiB');const bytes=Uint8Array.from(binary,c=>c.charCodeAt(0));const ext=match[1]==='image/jpeg'?'jpg':match[1].slice(6);asset=`${rootDir}/附件/图片-${++assetIndex}.${ext}`;assets.set(props.url,asset);files[asset]=bytes}result.props={...result.props as object,url:relativePath(currentPath,asset)}}
  return result}
 for(const {doc,path} of entries){const body=process(doc.body,path);const markdown=await exportMarkdown(body as unknown[]);const bytes=strToU8(markdown);totalBytes+=bytes.length;if(totalBytes>50*1024*1024)throw Error('导出内容总大小超过 50 MiB');files[path]=bytes}
 return zipSync(files,{level:6})
}
export function exportArchiveName(title:string){return safeName(title||'未命名')+'-子文档.zip'}
