import { test, expect } from '@playwright/test'

test('isolated UI shell edits and resets disposable data',async({page})=>{
 const loaded:string[]=[];page.on('request',request=>{if(request.url().includes('/src/data/db.ts')||request.url().includes('/src/data/browserRepository'))loaded.push(request.url())})
 await page.goto('/');await expect(page.getByRole('button',{name:'工作台',exact:true})).toBeVisible();await expect(page.locator('.tree-title').getByText('交通工程',{exact:true})).toBeVisible()
 await page.getByRole('button',{name:'＋ 新建',exact:true}).click();await page.getByRole('menu',{name:'新建'}).getByRole('menuitem',{name:'文档'}).click();await page.getByLabel('文档标题').fill('测试壳文档');const editor=page.locator('.bn-editor[contenteditable="true"]');await editor.fill('测试壳正文');await expect(page.getByText('已保存',{exact:true})).toBeVisible();await page.reload();await expect(page.getByLabel('文档标题')).toHaveValue('测试壳文档');await expect(editor).toContainText('测试壳正文')
 await page.keyboard.press('Control+k');await page.getByPlaceholder('搜索文档').fill('测试壳正文');await expect(page.getByRole('dialog').getByRole('button',{name:/测试壳文档/})).toBeVisible();await page.keyboard.press('Escape')
 await page.evaluate(()=>(window as unknown as {nexusUiShell:{reset:()=>void}}).nexusUiShell.reset());await page.reload();await expect(page.locator('.tree-title').getByText('测试壳文档',{exact:true})).toHaveCount(0);await expect(page.locator('.tree-title').getByText('交通工程',{exact:true})).toBeVisible();expect(loaded).toEqual([])
})
