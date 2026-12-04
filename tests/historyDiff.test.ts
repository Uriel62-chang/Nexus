import { describe, expect, it } from 'vitest'
import { compareHistory } from '../src/data/historyDiff'
import { validLiterature, validPdfPath, newLiterature } from '../src/data/literature'
const version=(title:string,text:string)=>({title,body:[{type:'paragraph',content:text}],text})
describe('history text comparison',()=>{
 it('shows unchanged, removed and added text including title changes',()=>{
  const before=version('旧标题','旧正文'),after=version('新标题','新正文');expect(compareHistory(before,after)).toEqual(expect.arrayContaining([{kind:'removed',text:'旧标题'},{kind:'added',text:'新标题'},{kind:'removed',text:'旧正文'},{kind:'added',text:'新正文'}]))
  expect(compareHistory(before,before).every(line=>line.kind==='same')).toBe(true)
 })
 it('ignores inline style splits while preserving the visible text',()=>{
  const before=version('标题','This is important.');const after={...before,body:[{type:'paragraph',content:[{type:'text',text:'This is ',styles:{}},{type:'text',text:'important',styles:{bold:true}},{type:'text',text:'.',styles:{}}]}]};expect(compareHistory(before,after)).toEqual([{kind:'same',text:'标题'},{kind:'same',text:'This is important.'}])
 })
 it('ignores styles and link metadata in table cells but detects changed text',()=>{
  const v=(cell:unknown)=>({title:'表格',body:[{type:'table',content:{type:'tableContent',rows:[{cells:[cell,[{type:'text',text:'B',styles:{}}]]}]}}],text:''})
  const plain=v([{type:'text',text:'Important',styles:{}}]),styled=v({type:'tableCell',content:[{type:'link',href:'https://example.org',content:[{type:'text',text:'Impor',styles:{italic:true}},{type:'text',text:'tant',styles:{bold:true}}]}]});expect(compareHistory(plain,styled).every(line=>line.kind==='same')).toBe(true);expect(compareHistory(plain,v([{type:'text',text:'Changed',styles:{}}])).some(line=>line.kind==='added')).toBe(true)
 })
 it('preserves adjacent references and math without adding spaces',()=>{
  const a={title:'引用',body:[{type:'paragraph',content:[{type:'text',text:'值为',styles:{}},{type:'inlineMath',props:{latex:'x+1'}},{type:'docRef',props:{targetId:'a',label:'参考'}}]}],text:''};const b=version('引用','值为x+1参考');expect(compareHistory(a,b).every(line=>line.kind==='same')).toBe(true)
 })
 it('bounds pathological comparisons',()=>{const big={title:'a',body:Array.from({length:1100},()=>({type:'paragraph',content:'x'})),text:''};expect(()=>compareHistory(big,big)).toThrow('对比内容过大')})
})
describe('PDF path compatibility',()=>{
 it('accepts local PDF paths and rejects URLs, shares, traversal and alternate streams',()=>{
  expect(validPdfPath(String.raw`C:\Papers\paper.PDF`)).toBe(true);expect(validPdfPath(String.raw`\\?\C:\Papers\paper.pdf`)).toBe(true)
  for(const value of ['https://example.org/file.pdf',String.raw`\\server\share\x.pdf`,String.raw`C:\x\..\y.pdf`,String.raw`C:\x.pdf:other`,String.raw`C:\x.exe`])expect(validPdfPath(value)).toBe(false)
 })
 it('keeps old records valid and round trips optional PDF paths',()=>{
  const old={...newLiterature(),title:'文献'};expect(validLiterature(old,new Set())).toBe(true);expect(validLiterature({...old,pdfPath:String.raw`C:\Papers\x.pdf`},new Set())).toBe(true);expect(validLiterature({...old,pdfPath:'https://example.com/x.pdf'},new Set())).toBe(true)
 })
})
