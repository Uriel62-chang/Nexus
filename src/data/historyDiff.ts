import type { HistoryPreview } from './historyModel'
export type DiffLine={kind:'same'|'added'|'removed';text:string}
/** Preserve inline adjacency; formatting and link destinations do not change visible text. */
function textContent(value:unknown):string {
 if(typeof value==='string')return value
 if(Array.isArray(value))return value.map(textContent).join('')
 if(!value||typeof value!=='object')return ''
 const node=value as Record<string,unknown>,props=node.props&&typeof node.props==='object'?node.props as Record<string,unknown>:undefined
 if(node.type==='text')return typeof node.text==='string'?node.text:''
 if(node.type==='docRef')return typeof props?.label==='string'?props.label:''
 if(node.type==='inlineMath'||node.type==='formula')return typeof props?.latex==='string'?props.latex:''
 if(node.type==='tableContent')return Array.isArray(node.rows)?node.rows.map(row=>{if(!row||typeof row!=='object')return '';const cells=(row as Record<string,unknown>).cells;return Array.isArray(cells)?cells.map(textContent).join('\t'):''}).join('\n'):''
 if(['image','file','audio','video'].includes(String(node.type)))return ''
 return textContent(node.content)
}
/** A bounded block-level text comparison. Non-text formatting and images are not compared. */
export function historyTextLines(version:HistoryPreview):string[]{
 const lines:string[]=[]
 const visit=(items:unknown[])=>{for(const item of items){if(!item||typeof item!=='object')continue;const b=item as Record<string,unknown>;const value=textContent(b);if(value)lines.push(...value.split(/\r?\n/));if(Array.isArray(b.children))visit(b.children)}}
 visit(version.body);return lines
}
export function compareHistory(before:HistoryPreview,after:HistoryPreview):DiffLine[]{
 const a=[before.title,...historyTextLines(before)],b=[after.title,...historyTextLines(after)]
 if(a.length>1500||b.length>1500||a.length*b.length>1_000_000)throw Error('对比内容过大，请分别查看版本')
 const width=b.length+1,table=new Uint32Array((a.length+1)*width)
 for(let i=a.length-1;i>=0;i--)for(let j=b.length-1;j>=0;j--)table[i*width+j]=a[i]===b[j]?table[(i+1)*width+j+1]+1:Math.max(table[(i+1)*width+j],table[i*width+j+1])
 const out:DiffLine[]=[];let i=0,j=0
 while(i<a.length||j<b.length){if(i<a.length&&j<b.length&&a[i]===b[j]){out.push({kind:'same',text:a[i]});i++;j++}else if(j<b.length&&(i===a.length||table[i*width+j+1]>=table[(i+1)*width+j])){out.push({kind:'added',text:b[j++]})}else{out.push({kind:'removed',text:a[i++]})}}
 return out
}
