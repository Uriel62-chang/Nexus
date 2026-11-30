import { BlockNoteEditor } from '@blocknote/core'
import { editorSchema } from '../components/referenceSchema'

export async function exportMarkdown(body:unknown[]):Promise<string>{
 const formulas=new Map<string,string>()
 const transform=(value:unknown):unknown=>{if(Array.isArray(value))return value.map(transform);if(!value||typeof value!=='object')return value;const item=value as Record<string,unknown>,props=item.props&&typeof item.props==='object'?item.props as Record<string,unknown>:undefined;if(item.type==='formula'&&typeof props?.latex==='string'){const token=`NexusFormula${crypto.randomUUID().replace(/-/g,'')}Token`;formulas.set(token,props.latex);return {type:'paragraph',content:token,...(item.children?{children:transform(item.children)}:{})}}const result:Record<string,unknown>={};for(const [key,v] of Object.entries(item))result[key]=transform(v);return result}
 const blocks=transform(body);const editor=BlockNoteEditor.create({schema:editorSchema,initialContent:Array.isArray(blocks)&&blocks.length?blocks as never:undefined});let markdown=await editor.blocksToMarkdownLossy(editor.document);for(const [token,latex] of formulas)markdown=markdown.replace(token,()=>`$$\n${latex}\n$$`);return markdown
}
