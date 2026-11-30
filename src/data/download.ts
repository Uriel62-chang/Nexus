import { invoke } from '@tauri-apps/api/core'
import { desktop } from './repository'

export async function download(name:string,content:string,type:string){name=name.replace(/[\\/:*?"<>|]/g,'_');if(desktop){return await invoke<boolean>('save_export',{name,content})}const url=URL.createObjectURL(new Blob([content],{type}));const a=document.createElement('a');a.href=url;a.download=name.replace(/[\\/:*?"<>|]/g,'_');a.click();setTimeout(()=>URL.revokeObjectURL(url),1000);return true}

export async function downloadBytes(name:string,content:Uint8Array,type:string){name=name.replace(/[\\/:*?"<>|]/g,'_');if(content.length>50*1024*1024)throw Error('导出文件超过 50 MiB');if(desktop)return await invoke<boolean>('save_export_bytes',{name,content:Array.from(content)});const bytes=new Uint8Array(content);const url=URL.createObjectURL(new Blob([bytes],{type}));const a=document.createElement('a');a.href=url;a.download=name;a.click();setTimeout(()=>URL.revokeObjectURL(url),1000);return true}
