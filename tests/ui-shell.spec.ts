import { test, expect } from '@playwright/test'

test('isolated UI shell edits and resets disposable data',async({page})=>{
 const loaded:string[]=[];page.on('request',request=>{if(request.url().includes('/src/data/db.ts')||request.url().includes('/src/data/browserRepository'))loaded.push(request.url())})
 await page.goto('/');await expect(page.getByRole('button',{name:'工作台',exact:true})).toBeVisible();await expect(page.locator('.tree-title').getByText('交通工程',{exact:true})).toBeVisible()
 await page.getByRole('button',{name:'＋ 新建',exact:true}).click();await page.getByRole('menu',{name:'新建'}).getByRole('menuitem',{name:'文档'}).click();await page.getByLabel('文档标题').fill('测试壳文档');const editor=page.locator('.bn-editor[contenteditable="true"]');await editor.fill('测试壳正文');await expect(page.getByText('已保存',{exact:true})).toBeVisible();await page.reload();await expect(page.getByLabel('文档标题')).toHaveValue('测试壳文档');await expect(editor).toContainText('测试壳正文')
 await page.keyboard.press('Control+k');await page.getByPlaceholder('搜索文档').fill('测试壳正文');await expect(page.getByRole('dialog').getByRole('button',{name:/测试壳文档/})).toBeVisible();await page.keyboard.press('Escape')
 await page.evaluate(()=>(window as unknown as {nexusUiShell:{reset:()=>void}}).nexusUiShell.reset());await page.reload();await expect(page.locator('.tree-title').getByText('测试壳文档',{exact:true})).toHaveCount(0);await expect(page.locator('.tree-title').getByText('交通工程',{exact:true})).toBeVisible();expect(loaded).toEqual([])
})

test('test adapter records, previews and restores history without IndexedDB',async({page})=>{
 await page.goto('/');await expect(page.getByRole('button',{name:'工作台',exact:true})).toBeVisible()
 const result=await page.evaluate(async()=>{const load=new Function('path','return import(path)') as (path:string)=>Promise<typeof import('../src/data/testRepository')>;const repo=await load('/src/data/testRepository.ts');const id='00000000-0000-4000-8000-000000000001';const before=await repo.getDocument(id);if(!before)throw Error('seed missing');await repo.recordHistory(id,'manual');const versions=await repo.listHistory(id);await repo.save(id,before.revision,[{type:'paragraph',content:'后续内容'}],'后续内容',1);let conflict=false;try{await repo.restoreHistory(id,versions[0].id,before.revision,before.title,1)}catch{conflict=true}const restored=await repo.restoreHistory(id,versions[0].id,before.revision+1,before.title,1);const preview=await repo.previewHistory(id,versions[0].id);return {conflict,revision:restored.document.revision,oldRevision:before.revision,preview:preview.text,count:(await repo.listHistory(id)).length}})
 expect(result.conflict).toBe(true);expect(result.revision).toBe(result.oldRevision+2);expect(result.preview).toContain('开始使用');expect(result.count).toBe(2)
})

test('history panel previews content and restores after confirmation',async({page})=>{
 await page.goto('/tests/ui-history.html');const dialog=page.getByRole('dialog',{name:'历史版本'});await expect(dialog).toBeVisible();await dialog.getByRole('button',{name:/欢迎使用 Nexus/}).click();await expect(dialog.locator('.history-preview')).toContainText('开始使用');await dialog.getByRole('button',{name:'恢复此版本'}).click();const confirm=page.getByRole('dialog',{name:'确认操作'});await expect(confirm).toContainText('历史记录会保留');await confirm.getByRole('button',{name:'确定'}).click();await expect(dialog).toHaveCount(0);await expect(page.getByRole('status')).toContainText('开始使用')
})

test('history panel reports a concurrent restore conflict',async({page})=>{
 await page.goto('/tests/ui-history.html?conflict=1');const dialog=page.getByRole('dialog',{name:'历史版本'});await dialog.getByRole('button',{name:/欢迎使用 Nexus/}).click();await expect(dialog.locator('.history-preview')).toContainText('开始使用');await dialog.getByRole('button',{name:'恢复此版本'}).click();await page.getByRole('dialog',{name:'确认操作'}).getByRole('button',{name:'确定'}).click();await expect(dialog.getByRole('alert')).toContainText('文档已发生变化');await expect(dialog).toBeVisible()
})

test('application opens history from the editor and saves a manual version',async({page})=>{
 await page.goto('/');await page.locator('.tree-title').getByText('欢迎使用 Nexus',{exact:true}).click();await expect(page.getByLabel('文档标题')).toHaveValue('欢迎使用 Nexus');await page.getByRole('button',{name:'历史版本'}).click()
 const dialog=page.getByRole('dialog',{name:'历史版本'});await expect(dialog).toBeVisible();await expect(dialog).toContainText('每篇最多 100 个版本');await expect(dialog).toContainText('最多保留 90 天');await expect(dialog).toContainText('256 MiB');await expect(dialog).toContainText('手动版本也可能被删除');await dialog.getByRole('button',{name:'保存版本'}).click();await expect(dialog.getByRole('status')).toContainText('版本已保存');await dialog.getByRole('button',{name:/欢迎使用 Nexus/}).click();await expect(dialog.locator('.history-preview')).toContainText('开始使用');await dialog.getByRole('button',{name:'关闭'}).click();await expect(dialog).toHaveCount(0)
})

test('JSON restore warns that document history will be cleared',async({page})=>{
 await page.goto('/');await page.getByRole('button',{name:'更多',exact:true}).click();await page.getByRole('menuitem',{name:'设置',exact:true}).click();await page.locator('input[type=file][aria-label="恢复 JSON 备份"]').setInputFiles({name:'history-clear.json',mimeType:'application/json',buffer:Buffer.from(JSON.stringify({schemaVersion:2,documents:[],literature:[]}))})
 const dialog=page.getByRole('dialog',{name:'确认操作'});await expect(dialog).toContainText('清除所有文档历史版本');await dialog.getByRole('button',{name:'取消'}).click();await expect(dialog).toHaveCount(0)
})
