import { afterEach, describe, expect, it, vi } from 'vitest'
import { makeDoc } from '../src/data/documentModel'
import { SaveQueue } from '../src/data/saveQueue'
afterEach(()=>{vi.useRealTimers();vi.restoreAllMocks()})
describe('save queue',()=>{
 it('serializes slow writes and saves the newest snapshot using the returned revision',async()=>{
  const doc=makeDoc('A'),calls:{id:string;revision:number;text:string}[]=[];let finish!:()=>void
  const writer=vi.fn(async(id:string,revision:number,body:unknown[],text:string)=>{calls.push({id,revision,text});if(revision===0)await new Promise<void>(r=>finish=r);return {...doc,body,text,revision:revision+1}})
  const states:string[]=[];const q=new SaveQueue(doc.id,0,writer,()=>{},s=>states.push(s));const body=[{content:[{text:'first'}]}];q.update(body);const first=q.flush();body[0].content[0].text='mutated';q.update([{content:[{text:'second'}]}]);const concurrent=q.flush();expect(calls).toEqual([{id:doc.id,revision:0,text:'first'}]);finish();expect(await first).toBe(true);expect(await concurrent).toBe(true);expect(calls).toEqual([{id:doc.id,revision:0,text:'first'},{id:doc.id,revision:1,text:'second'}]);expect(states.at(-1)).toBe('已保存');expect(q.unsaved).toBe(false);q.dispose()
 })
 it('retains the newest snapshot on failure and retries it',async()=>{const doc=makeDoc('A');let reject!:()=>void;const writer=vi.fn().mockImplementationOnce(()=>new Promise((_,r)=>reject=()=>r(Error('offline')))).mockImplementation(async(_id,revision,body,text)=>({...doc,body,text,revision:revision+1}));vi.spyOn(console,'error').mockImplementation(()=>{});const states:string[]=[];const q=new SaveQueue(doc.id,0,writer,()=>{},s=>states.push(s));q.update([{content:'old'}]);const first=q.flush();q.update([{content:'new'}]);reject();expect(await first).toBe(false);expect(q.unsaved).toBe(true);expect(states.at(-1)).toBe('保存失败');expect(await q.flush()).toBe(true);expect(writer.mock.calls[1][3]).toBe('new');q.dispose()})
 it('attempts a save within two seconds of continuous edits',async()=>{vi.useFakeTimers();const doc=makeDoc('A');const writer=vi.fn(async(_id,revision,body,text)=>({...doc,body,text,revision:revision+1}));const q=new SaveQueue(doc.id,0,writer,()=>{},()=>{});for(let i=0;i<5;i++){q.update([{content:String(i)}]);await vi.advanceTimersByTimeAsync(400)}expect(writer).toHaveBeenCalledTimes(1);expect(writer.mock.calls[0][3]).toBe('4');q.dispose()})
})
