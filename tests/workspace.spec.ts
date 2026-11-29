import { test, expect } from '@playwright/test'
test('create, edit, switch and reload persists content', async ({page}) => {
  await page.goto('/')
  await page.getByRole('button',{name:'＋ 新建文档',exact:true}).click()
  await page.getByLabel('文档标题').fill('持久化测试')
  const editor=page.locator('.bn-editor[contenteditable="true"]').first()
  await editor.click()
  await editor.fill('实际保存的正文')
  await page.getByRole('button',{name:'工作台',exact:true}).click()
  await page.getByRole('button',{name:'持久化测试',exact:true}).first().click()
  await expect(page.locator('.bn-editor')).toContainText('实际保存的正文')
  await page.reload()
  await expect(page.getByLabel('文档标题')).toHaveValue('持久化测试')
  await expect(page.locator('.bn-editor')).toContainText('实际保存的正文')
})

