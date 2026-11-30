import { invoke } from '@tauri-apps/api/core'
import { desktop } from './repository'

export async function download(name:string,content:string,type:string){name=name.replace(/[\\/:*?"<>|]/g,'_');if(desktop){return await invoke<boolean>('save_export',{name,content})}const url=URL.createObjectURL(new Blob([content],{type}));const a=document.createElement('a');a.href=url;a.download=name.replace(/[\\/:*?"<>|]/g,'_');a.click();setTimeout(()=>URL.revokeObjectURL(url),1000);return true}
