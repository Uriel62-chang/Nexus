import { plainText, type Doc } from '../data/documentModel'
export type SaveState = '已保存'|'保存中'|'保存失败'
type Writer=(id:string,revision:number,body:unknown[],text:string)=>Promise<Doc>
export class SaveQueue {
 private pending:unknown[]|null=null
 private running:Promise<boolean>|null=null
 private timer:ReturnType<typeof setTimeout>|undefined
 private maxTimer:ReturnType<typeof setTimeout>|undefined
 private id:string
 private revision:number
 private write:Writer
 private onSaved:(d:Doc)=>void
 private status:(s:SaveState)=>void
 constructor(id:string,revision:number,write:Writer,onSaved:(d:Doc)=>void,status:(s:SaveState)=>void){this.id=id;this.revision=revision;this.write=write;this.onSaved=onSaved;this.status=status}
 get unsaved(){return this.pending!==null||this.running!==null}
 update(body:unknown[]){this.pending=structuredClone(body);this.status('保存中');clearTimeout(this.timer);this.timer=setTimeout(()=>void this.flush(),500);if(!this.maxTimer)this.maxTimer=setTimeout(()=>void this.flush(),2000)}
 private clearTimers(){clearTimeout(this.timer);clearTimeout(this.maxTimer);this.timer=undefined;this.maxTimer=undefined}
 flush=():Promise<boolean>=>{
  this.clearTimers()
  if(this.running)return this.running
  if(!this.pending)return Promise.resolve(true)
  const run=async()=>{while(this.pending){const body=this.pending;this.pending=null;try{const saved=await this.write(this.id,this.revision,body,plainText(body));this.revision=saved.revision;this.onSaved(saved)}catch(e){this.pending=this.pending??body;this.status('保存失败');console.error(e);return false}}this.status('已保存');return true}
  const task=run();this.running=task
  void task.finally(()=>{if(this.running===task)this.running=null})
  return task
 }
 discard(){if(this.running)return false;this.clearTimers();this.pending=null;this.status('已保存');return true}
 dispose(){this.clearTimers()}
}
