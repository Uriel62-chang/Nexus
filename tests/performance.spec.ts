import { test, expect } from '@playwright/test'
import { performance } from 'node:perf_hooks'
test('performance: isolated 500 document workspace',async({page})=>{
 test.setTimeout(180000)
 await page.goto('/')
 await expect(page.locator('.tree-title').first()).toBeVisible()
 await page.evaluate(async()=>{const request=indexedDB.open('nexus-web-v2');const db=await new Promise<IDBDatabase>((resolve,reject)=>{request.onsuccess=()=>resolve(request.result);request.onerror=()=>reject(request.error)});await new Promise<void>((resolve,reject)=>{const tx=db.transaction(['documents','settings'],'readwrite');const store=tx.objectStore('documents');store.clear();for(let i=0;i<500;i++){const n=String(i).padStart(3,'0'),time=new Date(Date.now()+i).toISOString(),text=`searchtoken${n} `+'交通网络数据'.repeat(80);store.add({id:crypto.randomUUID(),parentId:null,title:`基准文档 ${n}`,body:[{type:'paragraph',content:text}],text,order:i,favorite:false,createdAt:time,updatedAt:time,deletedAt:null,deletionBatch:null,revision:0,links:[]})}tx.objectStore('settings').delete('current');tx.oncomplete=()=>resolve();tx.onerror=()=>reject(tx.error);tx.onabort=()=>reject(tx.error)});db.close()})
 await page.reload();await expect(page.locator('.sidebar').getByRole('button',{name:'基准文档 000',exact:true})).toBeVisible();await page.keyboard.press('Control+k');const input=page.getByPlaceholder('搜索文档');const searches:number[]=[]
 for(let i=0;i<20;i++){const n=String(i*17).padStart(3,'0'),start=performance.now();await input.fill(`searchtoken${n}`);await expect(page.getByRole('dialog').getByRole('button',{name:new RegExp(`基准文档 ${n}`)})).toBeVisible();searches.push(performance.now()-start)}
 await page.keyboard.press('Escape');const switches:number[]=[]
 for(let i=0;i<20;i++){const n=String(i*19).padStart(3,'0'),start=performance.now();await page.locator('.sidebar').getByRole('button',{name:`基准文档 ${n}`,exact:true}).click();await expect(page.getByLabel('文档标题')).toHaveValue(`基准文档 ${n}`);await expect(page.locator('.bn-editor')).toContainText(`searchtoken${n}`);await expect(page.locator('.bn-editor')).toHaveAttribute('contenteditable','true');switches.push(performance.now()-start)}
 const p95=(values:number[])=>[...values].sort((a,b)=>a-b)[Math.ceil(values.length*.95)-1]
 console.log(JSON.stringify({mode:'Playwright Chromium / Web IndexedDB',documents:500,samples:20,searchP95Ms:Math.round(p95(searches)),switchP95Ms:Math.round(p95(switches)),measurement:'test driver input/click through result/editor text visible'}))
})
