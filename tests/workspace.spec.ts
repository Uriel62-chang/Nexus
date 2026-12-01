import { test, expect, type Page } from '@playwright/test'
async function docMenu(page:Page,title:string){const row=page.locator('.tree-row').filter({has:page.getByRole('button',{name:title,exact:true})});await row.hover();await row.getByRole('button',{name:`${title}的操作`}).click()}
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

test('search, export and trash restore use persisted data', async ({page}) => {
  await page.goto('/')
  await page.getByRole('button',{name:'＋ 新建文档',exact:true}).click()
  await page.getByLabel('文档标题').fill('搜索专用 %_')
  await page.locator('.bn-editor[contenteditable="true"]').fill('独特正文')
  await expect(page.locator('.sidebar').getByRole('button',{name:'收藏',exact:true})).toHaveCount(0);await docMenu(page,'搜索专用 %_');await expect(page.getByRole('menuitemcheckbox',{name:'收藏'})).toHaveCount(0)
  const download=page.waitForEvent('download')
  await page.getByRole('menuitem',{name:'导出',exact:true}).click();await page.getByRole('menuitem',{name:'Markdown',exact:true}).click()
  const markdown=await download;expect(markdown.suggestedFilename()).toContain('.md');const fs=await import('node:fs/promises');expect(await fs.readFile((await markdown.path())!,'utf8')).toContain('独特正文')
  await page.keyboard.press('Control+k')
  await page.getByPlaceholder('搜索文档').fill('%_')
  await expect(page.getByRole('dialog').getByRole('button',{name:/搜索专用/})).toBeVisible()
  await page.keyboard.press('Enter')
  await docMenu(page,'搜索专用 %_');page.once('dialog', dialog=>dialog.accept())
  await page.getByRole('menuitem',{name:'删除',exact:true}).click()
  await page.getByRole('button',{name:'回收站',exact:true}).click()
  await expect(page.getByText('搜索专用 %_')).toBeVisible()
  await page.getByRole('button',{name:'恢复'}).click()
  await page.getByRole('button',{name:'搜索专用 %_',exact:true}).click()
  await expect(page.locator('.bn-editor')).toContainText('独特正文')
})
test('backup restores data and invalid backup preserves it',async({page})=>{
 await page.addInitScript(()=>{(window as unknown as {showSaveFilePicker:unknown}).showSaveFilePicker=async()=>({createWritable:async()=>({write:async(data:string)=>{(window as unknown as {savedBackup:string}).savedBackup=data},close:async()=>{}})})});await page.goto('/')
 await page.getByRole('button',{name:'＋ 新建文档',exact:true}).click()
 await page.getByLabel('文档标题').fill('备份原稿')
 await page.locator('.bn-editor[contenteditable="true"]').fill('备份正文')
 await page.getByRole('button',{name:'设置',exact:true}).click()
 const downloadPromise=page.waitForEvent('download')
 await page.getByRole('button',{name:'导出 JSON 备份'}).click()
 const download=await downloadPromise
 const backupPath=await download.path()
 const fs=await import('node:fs/promises');const exported=JSON.parse(await fs.readFile(backupPath!,'utf8'));const original=exported.documents.find((d:{title:string})=>d.title==='备份原稿');expect(JSON.stringify(original.body)).toContain('备份正文');expect(original.id).toBeTruthy();expect(original.revision).toBeGreaterThan(0)
 await page.getByRole('button',{name:'备份原稿',exact:true}).click()
 await page.getByLabel('文档标题').fill('修改之后')
 await page.getByRole('button',{name:'设置',exact:true}).click()
 page.once('dialog',dialog=>dialog.accept())
 await page.locator('input[type=file]').setInputFiles(backupPath!)
 await page.locator('.sidebar').getByRole('button',{name:'备份原稿',exact:true}).click();await expect(page.locator('.bn-editor')).toContainText('备份正文')
 await page.getByRole('button',{name:'设置',exact:true}).click()
 await page.locator('input[type=file]').setInputFiles({name:'bad.json',mimeType:'application/json',buffer:Buffer.from('{"schemaVersion":999,"documents":[]}')})
 await expect(page.getByRole('alert')).toContainText('恢复失败')
 await expect(page.getByRole('button',{name:'备份原稿',exact:true})).toBeVisible()
})
test('first launch provides example content only once',async({page})=>{
 await page.goto('/')
 await page.locator('.sidebar').getByRole('button',{name:'路网拓扑与最短路径',exact:true}).click()
 await expect(page.locator('.bn-editor')).toContainText('Dijkstra')
 await page.reload()
 await expect(page.locator('.bn-editor')).toContainText('Dijkstra')
 await expect(page.locator('.sidebar').getByRole('button',{name:'路网拓扑与最短路径',exact:true})).toHaveCount(1)
})
test('remote images are blocked by local resource policy',async({page})=>{
 await page.goto('/')
 const violation=page.evaluate(()=>new Promise<string>(resolve=>{document.addEventListener('securitypolicyviolation',e=>resolve(e.violatedDirective),{once:true});const img=document.createElement('img');img.src='https://remote.invalid/test.png';document.body.appendChild(img)}))
 expect(await violation).toContain('img-src')
})
test('literature persists, filters and is included in backup',async({page})=>{
 await page.addInitScript(()=>{(window as unknown as {showSaveFilePicker:unknown}).showSaveFilePicker=async()=>({createWritable:async()=>({write:async()=>{},close:async()=>{}})})});await page.goto('/')
 await page.getByRole('button',{name:'文献库',exact:true}).click()
 await expect(page.getByText('演示占位文献 1')).toBeVisible()
 await page.getByRole('button',{name:'新增文献'}).click()
 await page.getByLabel('文献标题').fill('测试论文')
 await page.getByLabel('文献作者').fill('作者甲')
 await page.getByLabel('文献年份').fill('2024')
 await page.getByLabel('文献阅读状态').selectOption('阅读中')
 await page.getByLabel('关联笔记').selectOption({label:'文献阅读笔记'})
 await page.getByRole('button',{name:'保存文献'}).click()
 await expect(page.getByRole('row').filter({hasText:'测试论文'})).toBeVisible()
 await page.reload()
 await page.getByRole('button',{name:'文献库',exact:true}).click()
 await page.getByLabel('阅读状态筛选').selectOption('阅读中')
 await expect(page.getByRole('row').filter({hasText:'测试论文'})).toContainText('作者甲')
 await expect(page.getByText('演示占位文献 1')).toHaveCount(0)
 await page.getByRole('row').filter({hasText:'测试论文'}).getByRole('button',{name:'编辑'}).click();await page.getByLabel('文献阅读状态').selectOption('已完成');await page.getByRole('button',{name:'保存文献'}).click();await expect(page.getByRole('row').filter({hasText:'测试论文'})).toHaveCount(0);await page.getByLabel('阅读状态筛选').selectOption('已完成');await expect(page.getByRole('row').filter({hasText:'测试论文'})).toContainText('已完成');await page.reload();await page.getByRole('button',{name:'文献库',exact:true}).click();await expect(page.getByRole('row').filter({hasText:'测试论文'})).toContainText('已完成');await page.getByRole('button',{name:'新增文献'}).click();await page.getByLabel('文献标题').fill('较早文献');await page.getByLabel('文献年份').fill('2020');await page.getByRole('button',{name:'保存文献'}).click();await expect(page.getByRole('row').filter({hasText:'较早文献'})).toBeVisible();await page.getByRole('button',{name:'年份降序'}).click();await expect(page.locator('tbody tr').first()).toContainText('较早文献')
 await page.getByRole('button',{name:'设置',exact:true}).click()
 const download=page.waitForEvent('download');await page.getByRole('button',{name:'导出 JSON 备份'}).click();const path=await (await download).path();const fs=await import('node:fs/promises');const backup=JSON.parse(await fs.readFile(path!,'utf8'));expect(backup.literature.some((x:{title:string})=>x.title==='测试论文')).toBe(true)
 await page.getByRole('button',{name:'文献库',exact:true}).click()
 const row=page.getByRole('row').filter({hasText:'测试论文'});page.once('dialog',dialog=>dialog.accept());await row.getByRole('button',{name:'删除'}).click();await expect(row).toHaveCount(0)
 await page.getByRole('button',{name:'设置',exact:true}).click();page.once('dialog',dialog=>dialog.accept());await page.locator('input[type=file]').setInputFiles(path!);await expect(page.getByRole('heading',{name:'欢迎使用 Nexus'})).toBeVisible()
 await page.getByRole('button',{name:'文献库',exact:true}).click();await expect(page.getByRole('row').filter({hasText:'测试论文'})).toContainText('作者甲')
})
test('document references survive rename, trash and restore',async({page})=>{
 await page.goto('/')
 await page.getByRole('button',{name:'＋ 新建文档',exact:true}).click();await page.getByLabel('文档标题').fill('引用目标')
 await page.getByRole('button',{name:'＋ 新建文档',exact:true}).click();await expect(page.getByLabel('文档标题')).toHaveValue('未命名');await page.getByLabel('文档标题').fill('引用来源')
 const editor=page.locator('.bn-editor[contenteditable="true"]');await editor.click();await page.keyboard.type('[[');await page.keyboard.insertText('引用目标')
 await page.locator('.bn-suggestion-menu-item').filter({hasText:'引用目标'}).click()
 await expect(editor.locator('.doc-reference')).toHaveText('引用目标')
 await page.locator('.sidebar').getByRole('button',{name:'引用目标',exact:true}).click()
 await expect(page.getByLabel('文档标题')).toHaveValue('引用目标')
 await page.getByLabel('文档标题').fill('目标新名')
 await expect(page.locator('.outline').getByRole('button',{name:'引用来源'})).toBeVisible()
 await page.locator('.outline').getByRole('button',{name:'引用来源'}).click();await expect(page.locator('.doc-reference')).toHaveText('目标新名')
 await page.locator('.sidebar').getByRole('button',{name:'目标新名',exact:true}).click();await docMenu(page,'目标新名');page.once('dialog',dialog=>dialog.accept());await page.getByRole('menuitem',{name:'删除',exact:true}).click()
 await page.locator('.sidebar').getByRole('button',{name:'引用来源',exact:true}).click();await expect(page.locator('.doc-reference')).toHaveText('文档已删除')
 await page.getByRole('button',{name:'回收站',exact:true}).click();await page.getByRole('button',{name:'恢复'}).click();await page.locator('.sidebar').getByRole('button',{name:'引用来源',exact:true}).click();await expect(page.locator('.doc-reference')).toHaveText('目标新名')
 await page.getByRole('button',{name:'关系图',exact:true}).click();await expect(page.getByTestId('graph-edge')).toHaveCount(4);await page.getByRole('button',{name:'打开 引用来源'}).click();await page.locator('.bn-editor[contenteditable="true"]').fill('没有引用');await page.locator('.sidebar').getByRole('button',{name:'目标新名',exact:true}).click();await expect(page.locator('.outline').getByRole('button',{name:'引用来源'})).toHaveCount(0);await page.getByRole('button',{name:'关系图',exact:true}).click();await expect(page.getByTestId('graph-edge')).toHaveCount(3)
})
test('formula block renders valid input and preserves errors after reload',async({page})=>{
 await page.goto('/');await page.getByRole('button',{name:'＋ 新建文档',exact:true}).click();await page.getByLabel('文档标题').fill('公式测试')
 await page.locator('.bn-editor[contenteditable="true"]').click();await page.keyboard.type('/');await page.keyboard.insertText('公式');await page.locator('.bn-suggestion-menu-item').filter({hasText:'公式'}).click()
 await page.getByRole('button',{name:'添加TeX公式'}).click();await expect(page.getByLabel('公式 LaTeX')).toBeFocused();await page.getByLabel('公式 LaTeX').dispatchEvent('keydown',{key:'Escape',isComposing:true});await expect(page.getByLabel('公式 LaTeX')).toBeVisible();await page.getByLabel('公式 LaTeX').fill('q=k\\cdot v');await expect(page.getByLabel('公式预览').locator('.katex')).toBeVisible();await page.keyboard.press('Enter');await expect(page.getByRole('button',{name:'编辑公式'})).toBeVisible()
 await page.getByRole('button',{name:'工作台',exact:true}).click();await page.locator('.sidebar').getByRole('button',{name:'公式测试',exact:true}).click();await expect(page.locator('.bn-editor .formula-block')).toHaveAttribute('data-latex','q=k\\cdot v');await page.getByRole('button',{name:'编辑公式'}).click();await expect(page.locator('.bn-editor .formula-block')).toHaveAttribute('data-latex','q=k\\cdot v')
 await page.getByLabel('公式 LaTeX').fill('\\badcommand{');await expect(page.locator('.formula-block [role=alert]')).toContainText('公式错误');await page.getByRole('button',{name:'工作台',exact:true}).click();await page.locator('.sidebar').getByRole('button',{name:'公式测试',exact:true}).click();await page.reload();await expect(page.getByRole('button',{name:'编辑公式'})).toContainText('公式错误');await page.getByRole('button',{name:'编辑公式'}).click();await expect(page.getByLabel('公式 LaTeX')).toHaveValue('\\badcommand{');await expect(page.locator('.formula-block [role=alert]')).toBeVisible()
})
test('local image survives reload and offline mode',async({page,context})=>{
 await page.goto('/');await page.getByRole('button',{name:'＋ 新建文档',exact:true}).click();await page.getByLabel('文档标题').fill('图片测试')
 await page.locator('.bn-editor[contenteditable="true"]').click();await page.keyboard.type('/image');await page.locator('.bn-suggestion-menu-item').filter({hasText:'图片'}).first().click()
 await page.locator('.bn-add-file-button').click()
 const png=Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+/eV0AAAAASUVORK5CYII=','base64')
 const chooser=page.waitForEvent('filechooser');await page.getByRole('button',{name:'上传图片'}).click();await (await chooser).setFiles({name:'pixel.png',mimeType:'image/png',buffer:png})
 const img=page.locator('.bn-editor img[src^="data:image/png"]');await expect(img).toHaveCount(1)
 await page.getByRole('button',{name:'工作台',exact:true}).click();await page.locator('.sidebar').getByRole('button',{name:'图片测试',exact:true}).click();await page.reload();await expect(page.locator('.bn-editor img[src^="data:image/png"]')).toHaveCount(1)
 await context.setOffline(true);const offlineImage=page.locator('.bn-editor img[src^="data:image/png"]');await expect(offlineImage).toBeVisible();await expect.poll(()=>offlineImage.evaluate((el:HTMLImageElement)=>el.naturalWidth)).toBeGreaterThan(0);await context.setOffline(false)
})
test('keyboard search and sidebar controls fit a narrow window',async({page})=>{
 await page.setViewportSize({width:960,height:640});await page.goto('/');await page.getByRole('button',{name:'切换侧栏'}).click();await expect(page.locator('.sidebar')).toHaveCount(0);await page.getByRole('button',{name:'切换侧栏'}).click();await page.keyboard.press('Control+k');await page.getByPlaceholder('搜索文档').fill('Dijkstra');await page.keyboard.press('ArrowDown');await page.keyboard.press('ArrowUp');await page.keyboard.press('Enter');await expect(page.getByLabel('文档标题')).toHaveValue('路网拓扑与最短路径');expect(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth)).toBe(true)
})
test('image size limit rejects oversized files and preserves text',async({page})=>{
 await page.goto('/');await page.getByRole('button',{name:'＋ 新建文档',exact:true}).click();const editor=page.locator('.bn-editor[contenteditable="true"]');await editor.fill('原始内容');await page.keyboard.press('End');await page.keyboard.press('Enter');await page.keyboard.type('/image');await page.locator('.bn-suggestion-menu-item').filter({hasText:'图片'}).first().click();await page.locator('.bn-add-file-button').click();const chooser=page.waitForEvent('filechooser');await page.getByRole('button',{name:'上传图片'}).click();await (await chooser).setFiles({name:'too-large.png',mimeType:'image/png',buffer:Buffer.alloc(5*1024*1024+1)});await expect(page.getByRole('alert').filter({hasText:'图片仅支持不超过 5 MiB'})).toBeVisible();await expect(editor).toContainText('原始内容')
})
test('cancelled or failed pre-restore backup leaves current data unchanged',async({page})=>{
 await page.addInitScript(()=>{(window as unknown as {pickerCalls:number}).pickerCalls=0;(window as unknown as {showSaveFilePicker:unknown}).showSaveFilePicker=async()=>{(window as unknown as {pickerCalls:number}).pickerCalls++;throw new DOMException('cancelled','AbortError')}})
 await page.goto('/');await page.getByRole('button',{name:'＋ 新建文档',exact:true}).click();await page.getByLabel('文档标题').fill('备份前');await page.getByRole('button',{name:'设置',exact:true}).click()
 const event=page.waitForEvent('download');await page.getByRole('button',{name:'导出 JSON 备份'}).click();const path=await (await event).path();await page.locator('.sidebar').getByRole('button',{name:'备份前',exact:true}).click();await page.getByLabel('文档标题').fill('当前内容');await page.getByRole('button',{name:'设置',exact:true}).click()
 page.once('dialog',dialog=>dialog.accept());await page.locator('input[type=file]').setInputFiles(path!);await expect.poll(()=>page.evaluate(()=>(window as unknown as {pickerCalls:number}).pickerCalls)).toBe(1);await expect(page.locator('.sidebar').getByRole('button',{name:'当前内容',exact:true})).toBeVisible()
 await page.evaluate(()=>{(window as unknown as {showSaveFilePicker:unknown}).showSaveFilePicker=async()=>({createWritable:async()=>({write:async()=>{throw Error('disk full')},close:async()=>{}})})});page.once('dialog',dialog=>dialog.accept());await page.locator('input[type=file]').setInputFiles(path!);await expect(page.getByRole('alert')).toContainText('disk full');await expect(page.locator('.sidebar').getByRole('button',{name:'当前内容',exact:true})).toBeVisible()
})
test('switch waits for an in-flight image upload before saving',async({page})=>{
 await page.addInitScript(()=>{const original=FileReader.prototype.readAsDataURL;FileReader.prototype.readAsDataURL=function(blob:Blob){setTimeout(()=>original.call(this,blob),700)}})
 await page.goto('/');await page.getByRole('button',{name:'＋ 新建文档',exact:true}).click();await page.getByLabel('文档标题').fill('慢图片')
 await page.locator('.bn-editor[contenteditable="true"]').click();await page.keyboard.type('/image');await page.locator('.bn-suggestion-menu-item').filter({hasText:'图片'}).first().click();await page.locator('.bn-add-file-button').click()
 const chooser=page.waitForEvent('filechooser');await page.getByRole('button',{name:'上传图片'}).click();await (await chooser).setFiles({name:'pixel.png',mimeType:'image/png',buffer:Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+/eV0AAAAASUVORK5CYII=','base64')});await page.getByRole('button',{name:'工作台',exact:true}).click();await page.locator('.sidebar').getByRole('button',{name:'慢图片',exact:true}).click();await expect(page.locator('.bn-editor img[src^="data:image/png"]')).toHaveCount(1)
})
test('ordinary table can be edited and persisted',async({page})=>{
 await page.goto('/');await page.locator('.sidebar').getByRole('button',{name:'文献阅读笔记',exact:true}).click();const cell=page.locator('.bn-editor table').getByText('待填写').first();await cell.click();await page.keyboard.press('Control+a');await page.keyboard.insertText('中文记录');await expect(page.locator('.bn-editor table')).toContainText('中文记录');await page.getByRole('button',{name:'工作台',exact:true}).click();await page.locator('.sidebar').getByRole('button',{name:'文献阅读笔记',exact:true}).click();await page.reload();await expect(page.locator('.bn-editor table')).toContainText('中文记录')
})
test('editing and search work after the running app goes offline',async({page,context})=>{
 await page.goto('/');await page.getByRole('button',{name:'＋ 新建文档',exact:true}).click();await page.getByLabel('文档标题').fill('离线笔记');await context.setOffline(true);await page.locator('.bn-editor[contenteditable="true"]').fill('离线可检索内容');await expect(page.getByText('已保存',{exact:true})).toBeVisible();await page.keyboard.press('Control+k');await page.getByPlaceholder('搜索文档').fill('离线可检索');await expect(page.getByRole('dialog').getByRole('button',{name:/离线笔记/})).toBeVisible();await context.setOffline(false)
})
test('search matches Chinese, case-insensitive English and literal punctuation',async({page})=>{
 await page.goto('/');await page.getByRole('button',{name:'＋ 新建文档',exact:true}).click();await page.getByLabel('文档标题').fill('搜索样例');await page.locator('.bn-editor[contenteditable="true"]').fill('路网 Alpha_Beta 100%');await page.getByRole('button',{name:'工作台',exact:true}).click();await page.keyboard.press('Control+k');const input=page.getByPlaceholder('搜索文档'),dialog=page.getByRole('dialog');await input.fill('alpha_beta');await expect(dialog.getByRole('button',{name:/搜索样例/})).toBeVisible();await input.fill('ALPHAxBETA');await expect(dialog.getByRole('button',{name:/搜索样例/})).toHaveCount(0);await input.fill('100%');await expect(dialog.getByRole('button',{name:/搜索样例/})).toBeVisible();await input.fill('路网');await expect(dialog.getByRole('button',{name:/搜索样例/})).toBeVisible()
})
test('empty search lists recently opened documents and retains order after reload',async({page})=>{
 await page.goto('/');await page.getByRole('button',{name:'＋ 新建文档',exact:true}).click();await page.getByLabel('文档标题').fill('最近甲');await page.getByRole('button',{name:'＋ 新建文档',exact:true}).click();await expect(page.getByLabel('文档标题')).toHaveValue('未命名');await page.getByLabel('文档标题').fill('最近乙');await page.locator('.sidebar').getByRole('button',{name:'最近甲',exact:true}).click();await page.keyboard.press('Control+k');await expect(page.getByRole('dialog').getByRole('button').first()).toContainText('最近甲');await page.keyboard.press('Escape');await page.reload();await expect(page.getByLabel('文档标题')).toHaveValue('最近甲');await page.keyboard.press('Control+k');await expect(page.getByRole('dialog').getByRole('button').first()).toContainText('最近甲')
})
test('tree rejects cycles and restores a deleted subtree without search leakage',async({page})=>{
 await page.goto('/');await page.getByRole('button',{name:'＋ 新建文档',exact:true}).click();await page.getByLabel('文档标题').fill('树父节点');await page.getByRole('button',{name:'＋ 新建文档',exact:true}).click();await expect(page.getByLabel('文档标题')).toHaveValue('未命名');await page.getByLabel('文档标题').fill('树子节点');await docMenu(page,'树子节点');await page.getByRole('menuitem',{name:'移动',exact:true}).click();const moveDialog=page.getByRole('dialog',{name:'移动文档'});await expect(moveDialog.locator('.move-tree').getByRole('radio',{name:'移至顶层'})).toHaveCount(0);await expect(moveDialog.getByRole('button',{name:'确认'})).toBeDisabled();await moveDialog.getByRole('radio',{name:'树父节点'}).check();await moveDialog.getByRole('button',{name:'确认'}).click();await expect(moveDialog).toBeHidden();await page.locator('.sidebar').getByRole('button',{name:'树父节点',exact:true}).click();await docMenu(page,'树父节点');await page.getByRole('menuitem',{name:'移动',exact:true}).click();await expect(moveDialog.getByRole('radio',{name:'树父节点 （当前文档）'})).toBeDisabled();await expect(moveDialog.getByRole('radio',{name:'树子节点'})).toBeDisabled();await moveDialog.getByRole('button',{name:'折叠 树父节点'}).click();await expect(moveDialog.getByRole('radio',{name:'树子节点'})).toHaveCount(0);await moveDialog.getByRole('button',{name:'展开 树父节点'}).click();await moveDialog.getByRole('radio',{name:'移至顶层'}).check();await moveDialog.getByRole('button',{name:'取消'}).click();await docMenu(page,'树父节点');page.once('dialog',dialog=>dialog.accept());await page.getByRole('menuitem',{name:'删除',exact:true}).click();await page.keyboard.press('Control+k');await page.getByPlaceholder('搜索文档').fill('树子节点');await expect(page.getByRole('dialog').getByRole('button',{name:/树子节点/})).toHaveCount(0);await page.keyboard.press('Escape');await page.getByRole('button',{name:'回收站',exact:true}).click();await expect(page.locator('.trash-table .trash-name').getByText('树父节点',{exact:true})).toBeVisible();await page.locator('.trash-table tbody tr').first().getByRole('button',{name:'恢复'}).click();await page.keyboard.press('Control+k');await page.getByPlaceholder('搜索文档').fill('树子节点');await expect(page.getByRole('dialog').getByRole('button',{name:/树子节点/})).toBeVisible()
})


test('display math converts typing and paste, persists and leaves invalid text intact',async({page})=>{
 await page.goto('/');await page.getByRole('button',{name:'＋ 新建文档',exact:true}).click();await page.getByLabel('文档标题').fill('自动公式')
 const editor=page.locator('.bn-editor[contenteditable="true"]');await editor.click();await page.keyboard.type('$$q=k\\cdot v$$')
 await expect(page.locator('.bn-editor .formula-block')).toHaveAttribute('data-latex','q=k\\cdot v');await expect(page.locator('.formula-block .katex')).toBeVisible()
 await page.getByRole('button',{name:'工作台',exact:true}).click();await page.locator('.sidebar').getByRole('button',{name:'自动公式',exact:true}).click();await page.reload();await expect(page.locator('.bn-editor .formula-block')).toHaveAttribute('data-latex','q=k\\cdot v')
 await page.getByRole('button',{name:'＋ 新建文档',exact:true}).click();await editor.click()
 await editor.evaluate(el=>{const data=new DataTransfer();data.setData('text/plain','$$\n\\frac{1}{2}\n$$');el.dispatchEvent(new ClipboardEvent('paste',{clipboardData:data,bubbles:true,cancelable:true}))})
 await expect(page.locator('.bn-editor .formula-block')).toHaveAttribute('data-latex','\\frac{1}{2}')
 await page.getByRole('button',{name:'＋ 新建文档',exact:true}).click();await editor.click();await page.keyboard.type('$$\\badcommand{$$');await expect(page.locator('.bn-editor .formula-block')).toHaveCount(0);await expect(editor).toContainText('$$\\badcommand{$$')
})

test('display math protects ordinary content and undo',async({page})=>{
 await page.goto('/');await page.getByRole('button',{name:'＋ 新建文档',exact:true}).click();const editor=page.locator('.bn-editor[contenteditable="true"]');await editor.click()
 await page.keyboard.type('$$x+1$$');await expect(page.locator('.bn-editor .formula-block')).toHaveAttribute('data-latex','x+1');await page.keyboard.press('Control+z');await expect(page.locator('.bn-editor .formula-block')).toHaveCount(0);await expect(editor).toContainText('$$x+1$$')
 await page.keyboard.press('Control+Shift+z');await expect(page.locator('.bn-editor .formula-block')).toHaveAttribute('data-latex','x+1')
 await page.getByRole('button',{name:'＋ 新建文档',exact:true}).click();await editor.click();await page.keyboard.type('prefix $$x$$');await expect(page.locator('.bn-editor .formula-block')).toHaveCount(0);await expect(editor).toContainText('prefix $$x$$')
 await page.getByRole('button',{name:'＋ 新建文档',exact:true}).click();await editor.click();await page.keyboard.type('/code');await page.locator('.bn-suggestion-menu-item').filter({hasText:'代码块'}).first().click();await page.keyboard.type('$$x$$');await expect(page.locator('.bn-editor .formula-block')).toHaveCount(0);await expect(editor).toContainText('$$x$$')
})

test('display math paste undo and protected contexts',async({page})=>{
 await page.goto('/');await page.getByRole('button',{name:'＋ 新建文档',exact:true}).click();const editor=page.locator('.bn-editor[contenteditable="true"]');await editor.click()
 const paste=async(text:string)=>editor.evaluate((el,text)=>{const data=new DataTransfer();data.setData('text/plain',text);el.dispatchEvent(new ClipboardEvent('paste',{clipboardData:data,bubbles:true,cancelable:true}))},text)
 await paste('$$x$$');await expect(page.locator('.bn-editor .formula-block')).toHaveAttribute('data-latex','x');await page.keyboard.press('Control+z');await expect(page.locator('.bn-editor .formula-block')).toHaveCount(0);await page.keyboard.press('Control+Shift+z');await expect(page.locator('.bn-editor .formula-block')).toHaveAttribute('data-latex','x')
 await page.getByRole('button',{name:'＋ 新建文档',exact:true}).click();await editor.click();await paste('$$\\badcommand{$$');await expect(editor).toContainText('$$\\badcommand{$$');await expect(page.locator('.bn-editor .formula-block')).toHaveCount(0)
 await page.getByRole('button',{name:'＋ 新建文档',exact:true}).click();await editor.click();await page.keyboard.type('before');await paste('$$x$$');await expect(editor).toContainText('before$$x$$');await expect(page.locator('.bn-editor .formula-block')).toHaveCount(0)
})

test('pasting a markdown document converts display math while preserving structure and fenced code',async({page})=>{
 await page.goto('/');await page.getByRole('button',{name:'＋ 新建文档',exact:true}).click();await page.getByLabel('文档标题').fill('交通粘贴测试');const editor=page.locator('.bn-editor[contenteditable="true"]');await editor.click()
 const markdown=['# 智能交通系统（ITS）概述','','## 系统架构','','- **感知层**：采集交通数据','- **通信层**：传输数据','','| 技术名称 | 主要功能 |','| --- | --- |','| 计算机视觉 | 目标检测 |','','交通流关系：','','$$','q = k \\cdot v','$$','','其中：','','- $q$：交通流量','','$$\\badcommand{$$','','```mermaid','graph TD','    A[采集] --> B[决策]','    $$x$$','```'].join('\n')
 await editor.evaluate((el,text)=>{const data=new DataTransfer();data.setData('text/plain',text);el.dispatchEvent(new ClipboardEvent('paste',{clipboardData:data,bubbles:true,cancelable:true}))},markdown)
 await expect(page.locator('.bn-editor .formula-block')).toHaveAttribute('data-latex','q = k \\cdot v');await expect(editor.locator('h1')).toContainText('智能交通系统');await expect(editor.locator('strong').first()).toContainText('感知层');await expect(editor.locator('table')).toContainText('计算机视觉');await expect(editor.getByRole('button',{name:'编辑行内公式'})).toHaveCount(1);await expect(editor).toContainText('$$\\badcommand{$$');await expect(editor).toContainText('$$x$$');await expect(editor).toContainText('graph TD')
 await page.getByRole('button',{name:'工作台',exact:true}).click();await page.locator('.sidebar').getByRole('button',{name:'交通粘贴测试',exact:true}).click();await page.reload();await expect(page.locator('.bn-editor .formula-block')).toHaveAttribute('data-latex','q = k \\cdot v');await expect(editor.locator('table')).toContainText('计算机视觉')
})

test('pasting markdown with formulas into existing text keeps text and supports undo',async({page})=>{
 await page.goto('/');await page.getByRole('button',{name:'＋ 新建文档',exact:true}).click();await page.getByLabel('文档标题').fill('已有正文公式');const editor=page.locator('.bn-editor[contenteditable="true"]');await editor.click();await page.keyboard.type('before AFTER');for(let i=0;i<6;i++)await page.keyboard.press('ArrowLeft')
 const markdown='## 标题\n\n正文\n\n$$\nq = k \\cdot v\n$$\n\n结尾'
 await editor.evaluate((el,text)=>{const data=new DataTransfer();data.setData('text/plain',text);el.dispatchEvent(new ClipboardEvent('paste',{clipboardData:data,bubbles:true,cancelable:true}))},markdown)
 await expect(page.locator('.bn-editor .formula-block')).toHaveAttribute('data-latex','q = k \\cdot v');await expect(editor).toContainText('before');await expect(editor).toContainText('AFTER');await expect(editor).toContainText('标题');await expect(editor).toContainText('结尾')
 await page.keyboard.press('Control+z');await expect(page.locator('.bn-editor .formula-block')).toHaveCount(0);await expect(editor).toContainText('before AFTER');await page.keyboard.press('Control+Shift+z');await expect(page.locator('.bn-editor .formula-block')).toHaveAttribute('data-latex','q = k \\cdot v')
 await page.getByRole('button',{name:'工作台',exact:true}).click();await page.locator('.sidebar').getByRole('button',{name:'已有正文公式',exact:true}).click();await page.reload();await expect(page.locator('.bn-editor .formula-block')).toHaveAttribute('data-latex','q = k \\cdot v')
})


test('inline math renders typed and pasted formulas, edits and persists',async({page})=>{
 await page.goto('/');await page.getByRole('button',{name:'＋ 新建文档',exact:true}).click();await page.getByLabel('文档标题').fill('行内公式测试');const editor=page.locator('.bn-editor[contenteditable="true"]');await editor.click();await page.keyboard.type('flow $q$');await expect(editor.getByRole('button',{name:'编辑行内公式'})).toHaveCount(1);await expect(editor).toContainText('flow')
 await page.keyboard.press('Control+z');await expect(editor.getByRole('button',{name:'编辑行内公式'})).toHaveCount(0);await expect(editor).toContainText('$q$');await page.keyboard.press('Control+Shift+z');await expect(editor.getByRole('button',{name:'编辑行内公式'})).toHaveCount(1)
 await editor.getByRole('button',{name:'编辑行内公式'}).click();await page.getByLabel('行内公式 LaTeX').fill('q_{m}');await page.keyboard.press('Enter');await expect(editor.locator('.inline-math .katex')).toBeVisible()
 await page.keyboard.press('End');await page.keyboard.press('Enter');await editor.evaluate(el=>{const data=new DataTransfer();data.setData('text/plain','- $q$：交通流量（veh/h）\n- $k$：交通密度（veh/km）\n- $v$：车辆平均速度（km/h）');el.dispatchEvent(new ClipboardEvent('paste',{clipboardData:data,bubbles:true,cancelable:true}))});await expect(editor.getByRole('button',{name:'编辑行内公式'})).toHaveCount(4);await expect(editor).toContainText('交通流量');await expect(editor).toContainText('车辆平均速度')
 await page.getByRole('button',{name:'工作台',exact:true}).click();await page.locator('.sidebar').getByRole('button',{name:'行内公式测试',exact:true}).click();await page.reload();await expect(editor.getByRole('button',{name:'编辑行内公式'})).toHaveCount(4);await editor.getByRole('button',{name:'编辑行内公式'}).first().click();await expect(page.getByLabel('行内公式 LaTeX')).toHaveValue('q_{m}')
})

test('inline math preserves code, invalid commands and escaped dollars',async({page})=>{
 await page.goto('/');await page.getByRole('button',{name:'＋ 新建文档',exact:true}).click();const editor=page.locator('.bn-editor[contenteditable="true"]');await editor.click();const text='`$x$` and \\$y$ and $\\badcommand{$ and $q$\n\n```text\n$z$\n```';await editor.evaluate((el,text)=>{const data=new DataTransfer();data.setData('text/plain',text);el.dispatchEvent(new ClipboardEvent('paste',{clipboardData:data,bubbles:true,cancelable:true}))},text);await expect(editor.getByRole('button',{name:'编辑行内公式'})).toHaveCount(1);await expect(editor).toContainText('$x$');await expect(editor).toContainText('$\\badcommand{$');await expect(editor).toContainText('$z$')
})

test('inline formula is included in exported markdown and JSON backup',async({page})=>{
 await page.goto('/');await page.getByRole('button',{name:'＋ 新建文档',exact:true}).click();await page.getByLabel('文档标题').fill('行内导出');const editor=page.locator('.bn-editor[contenteditable="true"]');await editor.click();await page.keyboard.type('$q$');await expect(editor.getByRole('button',{name:'编辑行内公式'})).toHaveCount(1)
 await docMenu(page,'行内导出');const event=page.waitForEvent('download');await page.getByRole('menuitem',{name:'导出',exact:true}).click();await page.getByRole('menuitem',{name:'Markdown',exact:true}).click();const fs=await import('node:fs/promises');const markdown=await fs.readFile((await (await event).path())!,'utf8');expect(markdown).toContain('$q$')
 await page.getByRole('button',{name:'设置',exact:true}).click();const backupEvent=page.waitForEvent('download');await page.getByRole('button',{name:'导出 JSON 备份'}).click();const backup=JSON.parse(await fs.readFile((await (await backupEvent).path())!,'utf8'));expect(JSON.stringify(backup)).toContain('inlineMath');expect(JSON.stringify(backup)).toContain('"latex":"q"')
})

test('mixed traffic markdown converts display and inline formulas without blank separators',async({page})=>{
 await page.goto('/');await page.getByRole('button',{name:'＋ 新建文档',exact:true}).click();const editor=page.locator('.bn-editor[contenteditable="true"]');await editor.click()
 const text='## 4. 交通流基本模型\n交通流量、交通密度与平均速度之间的基本关系为：\n$$\nq = k \\cdot v\n$$\n其中：\n- $q$：交通流量（veh/h）\n- $k$：交通密度（veh/km）\n- $v$：车辆平均速度（km/h）'
 await editor.evaluate((el,text)=>{const data=new DataTransfer();data.setData('text/plain',text);data.setData('text/html','<p>HTML clipboard</p>');el.dispatchEvent(new ClipboardEvent('paste',{clipboardData:data,bubbles:true,cancelable:true}))},text)
 await expect(editor.locator('.formula-block')).toHaveAttribute('data-latex','q = k \\cdot v');await expect(editor.getByRole('button',{name:'编辑行内公式'})).toHaveCount(3);await expect(editor).toContainText('交通流基本模型')
})

test('mixed formulas replace selected existing content on paste',async({page})=>{
 await page.goto('/');await page.getByRole('button',{name:'＋ 新建文档',exact:true}).click();const editor=page.locator('.bn-editor[contenteditable="true"]');await editor.click();await page.keyboard.type('原内容');await page.keyboard.press('Control+a')
 const text='正文\n\n$$\nq = k \\cdot v\n$$\n\n- $q$：流量\n- $k$：密度\n- $v$：速度'
 await editor.evaluate((el,text)=>{const data=new DataTransfer();data.setData('text/plain',text);el.dispatchEvent(new ClipboardEvent('paste',{clipboardData:data,bubbles:true,cancelable:true}))},text)
 await expect(editor.locator('.formula-block')).toHaveAttribute('data-latex','q = k \\cdot v');await expect(editor.getByRole('button',{name:'编辑行内公式'})).toHaveCount(3);await expect(editor).not.toContainText('原内容')
 await page.keyboard.press('Control+z');await expect(editor).toContainText('原内容')
})

test('invalid display formula can be repaired with keyboard after reopening',async({page})=>{
 await page.goto('/');await page.getByRole('button',{name:'＋ 新建文档',exact:true}).click();await page.getByLabel('文档标题').fill('错误公式键盘修复');const editor=page.locator('.bn-editor[contenteditable="true"]');await editor.click();await page.keyboard.type('/');await page.keyboard.insertText('公式');await page.locator('.bn-suggestion-menu-item').filter({hasText:'公式'}).click();await page.getByRole('button',{name:'添加TeX公式'}).click();const input=page.getByLabel('公式 LaTeX');await input.fill('\\badcommand{');await page.keyboard.press('Enter');await page.getByRole('button',{name:'工作台',exact:true}).click();await page.locator('.sidebar').getByRole('button',{name:'错误公式键盘修复',exact:true}).click();await page.reload();await page.getByRole('button',{name:'编辑公式'}).click();await expect(input).toBeFocused();expect(await input.evaluate(el=>!!el.closest('.bn-editor'))).toBe(false);await expect.poll(()=>input.evaluate((el:HTMLTextAreaElement)=>[el.selectionStart,el.selectionEnd])).toEqual([0,'\\badcommand{'.length]);await page.keyboard.type('q=k\\cdot v');await expect(input).toHaveValue('q=k\\cdot v');await page.keyboard.press('Enter');await expect(page.locator('.formula-block .katex')).toBeVisible();await expect(page.locator('.bn-editor .formula-block')).toHaveAttribute('data-latex','q=k\\cdot v')
})

test('display formula accepts sequential corrections and remains focused',async({page})=>{
 await page.goto('/');await page.getByRole('button',{name:'＋ 新建文档',exact:true}).click();const editor=page.locator('.bn-editor[contenteditable="true"]');await editor.click();await page.keyboard.type('/');await page.keyboard.insertText('公式');await page.locator('.bn-suggestion-menu-item').filter({hasText:'公式'}).click();await page.getByRole('button',{name:'添加TeX公式'}).click();const input=page.getByLabel('公式 LaTeX');await input.fill('\\badcommand{');await page.keyboard.press('Enter');await page.getByRole('button',{name:'编辑公式'}).click();await input.click();await page.waitForTimeout(50);await expect(input).toBeFocused();await page.keyboard.press('End');await page.keyboard.press('Backspace');await expect(input).toHaveValue('\\badcommand');await expect(input).toBeFocused();await page.keyboard.press('Backspace');await expect(input).toHaveValue('\\badcomman');await expect(input).toBeFocused();await page.keyboard.type('d');await expect(input).toHaveValue('\\badcommand');await expect(input).toBeFocused()
})

test('formatting toolbar mouse clicks apply and persist text styles and colors',async({page})=>{
 await page.goto('/');await page.getByRole('button',{name:'＋ 新建文档',exact:true}).click();await page.getByLabel('文档标题').fill('文字样式验收');const editor=page.locator('.bn-editor[contenteditable="true"]');await editor.click();await page.keyboard.insertText('格式测试文字');const rect=await editor.locator('p').first().evaluate(el=>{const range=document.createRange();range.selectNodeContents(el);const box=range.getBoundingClientRect();return {left:box.left,right:box.right,y:box.top+box.height/2}});await page.mouse.move(rect.left+1,rect.y);await page.mouse.down();await page.mouse.move(rect.right+2,rect.y,{steps:8});await page.mouse.up();await expect.poll(()=>page.evaluate(()=>String(window.getSelection()))).toBe('格式测试文字')
 await page.getByRole('button',{name:'加粗',exact:true}).click();await expect(editor.locator('strong')).toHaveText('格式测试文字');await page.getByRole('button',{name:'斜体',exact:true}).click();await expect(editor.locator('em')).toHaveText('格式测试文字');await page.getByRole('button',{name:'下划线',exact:true}).click();await expect(editor.locator('u')).toHaveText('格式测试文字')
 await page.getByRole('button',{name:'颜色',exact:true}).click();await page.getByRole('menuitem',{name:'A 红色'}).first().click();await expect(editor.locator('[data-style-type="textColor"][data-value="red"]')).toContainText('格式测试文字');await expect.poll(()=>page.evaluate(()=>String(window.getSelection()))).toBe('格式测试文字');const selectedColors=await editor.locator('[data-style-type="textColor"][data-value="red"]').evaluate(el=>({text:getComputedStyle(el).color,selection:getComputedStyle(el,'::selection').color,background:getComputedStyle(el,'::selection').backgroundColor}));expect(selectedColors.text).toBe('rgb(224, 62, 62)');expect(selectedColors.background).toBe('rgba(90, 130, 180, 0.26)');await expect(page.getByRole('menu',{name:'颜色'})).toBeHidden();await page.getByRole('button',{name:'工作台',exact:true}).click();await page.locator('.sidebar').getByRole('button',{name:'文字样式验收',exact:true}).click();await page.reload();await expect(editor.locator('strong')).toHaveText('格式测试文字');await expect(editor.locator('em')).toHaveText('格式测试文字');await expect(editor.locator('u')).toHaveText('格式测试文字');await expect(editor.locator('[data-style-type="textColor"][data-value="red"]')).toContainText('格式测试文字')
})


test('formatting shortcuts apply to a mouse selection and survive reload',async({page})=>{
 await page.goto('/');await page.getByRole('button',{name:'＋ 新建文档',exact:true}).click();await page.getByLabel('文档标题').fill('快捷键样式验收');const editor=page.locator('.bn-editor[contenteditable="true"]');await editor.click();await page.keyboard.insertText('加粗诊断文字');const box=await editor.locator('p').first().evaluate(el=>{const range=document.createRange();range.selectNodeContents(el);const rect=range.getBoundingClientRect();return {left:rect.left,right:rect.right,y:rect.top+rect.height/2}});await page.mouse.move(box.left+1,box.y);await page.mouse.down();await page.mouse.move(box.right+2,box.y,{steps:8});await page.mouse.up();await expect.poll(()=>page.evaluate(()=>String(window.getSelection()))).toBe('加粗诊断文字');await page.keyboard.press('Control+b');await expect(editor.locator('strong')).toHaveText('加粗诊断文字');await page.getByRole('button',{name:'工作台',exact:true}).click();await page.locator('.sidebar').getByRole('button',{name:'快捷键样式验收',exact:true}).click();await page.reload();await expect(editor.locator('strong')).toHaveText('加粗诊断文字')
})

test('formatting text pasted as inline code converts the selection and is undoable',async({page})=>{
 await page.goto('/');await page.getByRole('button',{name:'＋ 新建文档',exact:true}).click();await page.getByLabel('文档标题').fill('代码文字加粗验收');const editor=page.locator('.bn-editor[contenteditable="true"]');await editor.click();await editor.evaluate(el=>{const data=new DataTransfer();data.setData('text/plain','加粗诊断文字');data.setData('text/html','<p><code>加粗诊断文字</code></p>');el.dispatchEvent(new ClipboardEvent('paste',{clipboardData:data,bubbles:true,cancelable:true}))});await expect(editor.locator('code')).toHaveText('加粗诊断文字');await editor.locator('code').click();await page.keyboard.press('End');await page.keyboard.press('Shift+Home');await expect(page.getByRole('button',{name:'代码标记'})).toHaveAttribute('aria-pressed','true');await page.getByRole('button',{name:'加粗',exact:true}).click();await expect(editor.locator('strong')).toHaveText('加粗诊断文字');await expect(editor.locator('code')).toHaveCount(0);await page.keyboard.press('Control+z');await expect(editor.locator('code')).toHaveText('加粗诊断文字');await expect(editor.locator('strong')).toHaveCount(0);await page.keyboard.press('Control+Shift+z');await expect(editor.locator('strong')).toHaveText('加粗诊断文字');await page.getByRole('button',{name:'工作台',exact:true}).click();await page.locator('.sidebar').getByRole('button',{name:'代码文字加粗验收',exact:true}).click();await page.reload();await expect(editor.locator('strong')).toHaveText('加粗诊断文字')
})

test('color and keyboard bold work on selected inline code text',async({page})=>{
 await page.goto('/');await page.getByRole('button',{name:'＋ 新建文档',exact:true}).click();await page.getByLabel('文档标题').fill('代码颜色验收');const editor=page.locator('.bn-editor[contenteditable="true"]');await editor.click();const paste=async()=>editor.evaluate(el=>{const data=new DataTransfer();data.setData('text/plain','路网 Alpha_Beta 100%');data.setData('text/html','<p><code>路网 Alpha_Beta 100%</code></p>');el.dispatchEvent(new ClipboardEvent('paste',{clipboardData:data,bubbles:true,cancelable:true}))});await paste();await expect(editor.locator('code')).toHaveText('路网 Alpha_Beta 100%');await editor.locator('code').click();await page.keyboard.press('End');await page.keyboard.press('Shift+Home');await page.getByRole('button',{name:'颜色',exact:true}).click();await page.getByRole('menuitem',{name:'A 红色'}).first().click();await expect(editor.locator('[data-style-type="textColor"][data-value="red"]')).toHaveText('路网 Alpha_Beta 100%');await expect(page.getByRole('menu',{name:'颜色'})).toBeHidden();await expect(editor.locator('code')).toHaveCount(0);await page.keyboard.press('Control+z');await expect(editor.locator('code')).toHaveText('路网 Alpha_Beta 100%');await page.keyboard.press('Control+Shift+z');await expect(editor.locator('[data-style-type="textColor"][data-value="red"]')).toHaveText('路网 Alpha_Beta 100%')
 await page.getByRole('button',{name:'＋ 新建文档',exact:true}).click();await expect(page.getByLabel('文档标题')).toHaveValue('未命名');await editor.click();await paste();await editor.locator('code').click();await page.keyboard.press('End');await page.keyboard.press('Shift+Home');await page.keyboard.press('Control+b');await expect(editor.locator('strong')).toHaveText('路网 Alpha_Beta 100%');await expect(editor.locator('code')).toHaveCount(0)
})

test('formatting part of inline code changes only the selected text',async({page})=>{
 await page.goto('/');await page.getByRole('button',{name:'＋ 新建文档',exact:true}).click();const editor=page.locator('.bn-editor[contenteditable="true"]');await editor.click();await editor.evaluate(el=>{const data=new DataTransfer();data.setData('text/plain','前缀ABC后缀');data.setData('text/html','<p><code>前缀ABC后缀</code></p>');el.dispatchEvent(new ClipboardEvent('paste',{clipboardData:data,bubbles:true,cancelable:true}))});await editor.locator('code').evaluate(el=>{const node=document.createTreeWalker(el,NodeFilter.SHOW_TEXT).nextNode();if(!node)throw Error('missing code text');const range=document.createRange();range.setStart(node,2);range.setEnd(node,5);const selection=window.getSelection();if(!selection)throw Error('missing selection');selection.removeAllRanges();selection.addRange(range);document.dispatchEvent(new Event('selectionchange'))});await expect.poll(()=>page.evaluate(()=>String(window.getSelection()))).toBe('ABC');await page.getByRole('button',{name:'加粗',exact:true}).click();await expect(editor.locator('strong')).toHaveText('ABC');await expect(editor.locator('code')).toHaveCount(2);await expect(editor.locator('code').first()).toHaveText('前缀');await expect(editor.locator('code').last()).toHaveText('后缀');await page.keyboard.press('Control+z');await expect(editor.locator('code')).toHaveText('前缀ABC后缀')
})

test('inline code format can be toggled from the toolbar',async({page})=>{
 await page.goto('/');await page.getByRole('button',{name:'＋ 新建文档',exact:true}).click();const editor=page.locator('.bn-editor[contenteditable="true"]');await editor.click();await page.keyboard.insertText('代码切换');await page.keyboard.press('Shift+Home');const codeButton=page.getByRole('button',{name:'代码标记'});await expect(codeButton).toBeVisible();await codeButton.click();await expect(editor.locator('code')).toHaveText('代码切换');await expect(codeButton).toHaveAttribute('aria-pressed','true');await codeButton.click();await expect(editor.locator('code')).toHaveCount(0);await expect(editor).toContainText('代码切换')
})

test('italic, underline and background color work on inline code selections',async({page})=>{
 await page.goto('/');await page.getByRole('button',{name:'＋ 新建文档',exact:true}).click();const editor=page.locator('.bn-editor[contenteditable="true"]');const paste=async()=>{await editor.click();await editor.evaluate(el=>{const data=new DataTransfer();data.setData('text/plain','样式文字');data.setData('text/html','<p><code>样式文字</code></p>');el.dispatchEvent(new ClipboardEvent('paste',{clipboardData:data,bubbles:true,cancelable:true}))});await expect(editor.locator('code')).toHaveText('样式文字');await editor.locator('code').click();await page.keyboard.press('End');await page.keyboard.press('Shift+Home')}
 await paste();await page.getByRole('button',{name:'斜体',exact:true}).click();await expect(editor.locator('em')).toHaveText('样式文字');await expect(editor.locator('code')).toHaveCount(0)
 await page.getByLabel('文档标题').fill('斜体验收');await page.getByRole('button',{name:'＋ 新建文档',exact:true}).click();await expect(page.getByLabel('文档标题')).toHaveValue('未命名');await paste();await page.keyboard.press('Control+u');await expect(editor.locator('u')).toHaveText('样式文字');await expect(editor.locator('code')).toHaveCount(0)
 await page.getByLabel('文档标题').fill('下划线验收');await page.getByRole('button',{name:'＋ 新建文档',exact:true}).click();await expect(page.getByLabel('文档标题')).toHaveValue('未命名');await paste();await page.getByRole('button',{name:'颜色',exact:true}).click();await page.getByRole('menuitem',{name:'A 蓝色'}).nth(1).click();await expect(editor.locator('[data-style-type="backgroundColor"][data-value="blue"]')).toHaveText('样式文字');await expect(editor.locator('code')).toHaveCount(0)
})


test('tree menu operates on another document and both panels reopen',async({page})=>{
 await page.goto('/');await page.getByRole('button',{name:'＋ 新建文档',exact:true}).click();await page.getByLabel('文档标题').fill('菜单目标');await page.locator('.bn-editor[contenteditable="true"]').fill('目标文档正文');await page.getByRole('button',{name:'＋ 新建文档',exact:true}).click();await expect(page.getByLabel('文档标题')).toHaveValue('未命名');await page.getByLabel('文档标题').fill('当前文档');await page.locator('.bn-editor[contenteditable="true"]').fill('当前正文');
 await docMenu(page,'菜单目标');const download=page.waitForEvent('download');await page.getByRole('menuitem',{name:'导出',exact:true}).click();await page.getByRole('menuitem',{name:'Markdown',exact:true}).click();const fs=await import('node:fs/promises');expect(await fs.readFile((await (await download).path())!,'utf8')).toContain('目标文档正文');await expect(page.getByLabel('文档标题')).toHaveValue('当前文档');
 await docMenu(page,'菜单目标');page.once('dialog',dialog=>dialog.accept());await page.getByRole('menuitem',{name:'删除',exact:true}).click();await expect(page.getByLabel('文档标题')).toHaveValue('当前文档');await expect(page.locator('.sidebar').getByRole('button',{name:'菜单目标',exact:true})).toHaveCount(0);
 await page.getByRole('button',{name:'切换侧栏'}).click();await expect(page.locator('.sidebar')).toHaveCount(0);await page.getByRole('button',{name:'切换侧栏'}).click();await expect(page.locator('.sidebar')).toBeVisible();await page.getByRole('button',{name:'切换大纲'}).click();await expect(page.locator('.outline')).toHaveCount(0);await page.getByRole('button',{name:'切换大纲'}).click();await expect(page.locator('.outline')).toBeVisible()
})


test('tree hover reveals actions and plus creates a child',async({page})=>{
 await page.goto('/');await page.getByRole('button',{name:'＋ 新建文档',exact:true}).click();await page.getByLabel('文档标题').fill('悬停父文档');const row=page.locator('.tree-row').filter({has:page.getByRole('button',{name:'悬停父文档',exact:true})});await page.locator('main').hover();await expect(row.locator('.tree-menu-trigger')).toBeHidden();await expect(row.locator('.tree-add-trigger')).toBeHidden();await row.hover();await expect(row.locator('.tree-menu-trigger')).toBeVisible();await expect(row.locator('.tree-add-trigger')).toBeVisible();await row.getByRole('button',{name:'悬停父文档的操作'}).click();await expect(page.getByRole('menu').locator('[role^="menuitem"]')).toHaveText(['移动','导出','删除']);await page.getByRole('menuitem',{name:'导出',exact:true}).click();await expect(page.getByRole('menuitem',{name:'Markdown',exact:true})).toBeVisible();await page.getByRole('menuitem',{name:'‹ 返回'}).click();await page.keyboard.press('Escape');await row.hover();await row.getByRole('button',{name:'新建 悬停父文档 的子文档'}).click();await expect(page.getByLabel('文档标题')).toHaveValue('未命名');await page.getByLabel('文档标题').fill('悬停子文档');await expect(page.locator('.tree-row').filter({has:page.getByRole('button',{name:'悬停子文档',exact:true})})).toBeVisible();
})



test('move dialog moves a nested document to top level and persists',async({page})=>{
 await page.goto('/');await page.getByRole('button',{name:'＋ 新建文档',exact:true}).click();await page.getByLabel('文档标题').fill('移动父文档');const parent=page.locator('.tree-row').filter({has:page.getByRole('button',{name:'移动父文档',exact:true})});await parent.hover();await parent.getByRole('button',{name:'新建 移动父文档 的子文档'}).click();await expect(page.getByLabel('文档标题')).toHaveValue('未命名');await page.getByLabel('文档标题').fill('移动子文档');await docMenu(page,'移动子文档');await page.getByRole('menuitem',{name:'移动',exact:true}).click();const dialog=page.getByRole('dialog',{name:'移动文档'});await dialog.getByRole('radio',{name:'移至顶层'}).check();await dialog.getByRole('button',{name:'确认'}).click();await expect(dialog).toBeHidden();await page.reload();await docMenu(page,'移动子文档');await page.getByRole('menuitem',{name:'移动',exact:true}).click();const parentRow=dialog.locator('.move-tree-row').filter({has:page.getByRole('radio',{name:'移动父文档',exact:true})});const childRow=dialog.locator('.move-tree-row').filter({has:page.getByRole('radio',{name:'移动子文档 （当前文档）'})});expect(await parentRow.evaluate(el=>getComputedStyle(el).paddingLeft)).toBe(await childRow.evaluate(el=>getComputedStyle(el).paddingLeft));
})


test('workbench recent edits show real paths and timestamps and open documents',async({page})=>{
 await page.goto('/');await page.getByRole('button',{name:'＋ 新建文档',exact:true}).click();await page.getByLabel('文档标题').fill('工作台父文档');const parent=page.locator('.tree-row').filter({has:page.getByRole('button',{name:'工作台父文档',exact:true})});await parent.hover();await parent.getByRole('button',{name:'新建 工作台父文档 的子文档'}).click();await expect(page.getByLabel('文档标题')).toHaveValue('未命名');await page.getByLabel('文档标题').fill('工作台子文档');await page.locator('.bn-editor[contenteditable="true"]').fill('工作台测试内容');await page.getByRole('button',{name:'工作台',exact:true}).click();await expect(page.locator('main')).toContainText('创建文档，整理思考。');await expect(page.locator('main')).not.toContainText('内容保存在');const list=page.locator('.recent-list');const row=list.locator('.recent-row').filter({hasText:'工作台子文档'});await expect(row.locator('.recent-path')).toHaveText('知识库 / 工作台父文档');await expect(row.locator('time')).toHaveAttribute('datetime',/\d{4}-\d\d-\d\d/);await expect(row.locator('time')).not.toHaveText('时间未知');await expect(list.locator('.recent-row').first()).toContainText('工作台子文档');await row.click();await expect(page.getByLabel('文档标题')).toHaveValue('工作台子文档');await expect(page.locator('.bn-editor')).toContainText('工作台测试内容');
})


test('panel controls appear at edges and remain usable after collapsing',async({page})=>{
 await page.goto('/');await page.locator('main').hover();const left=page.getByRole('button',{name:'切换侧栏'}),right=page.getByRole('button',{name:'切换大纲'});await expect(left).toHaveCSS('opacity','0');await expect(right).toHaveCSS('opacity','0');await left.hover();await expect(left).toHaveCSS('opacity','1');await left.click();await expect(page.locator('.sidebar')).toHaveCount(0);await left.hover();await expect(left).toHaveCSS('opacity','1');await left.click();await expect(page.locator('.sidebar')).toBeVisible();await right.hover();await expect(right).toHaveCSS('opacity','1');await right.click();await expect(page.locator('.outline')).toHaveCount(0);await right.hover();await right.click();await expect(page.locator('.outline')).toBeVisible();await page.locator('main').hover();await expect(right).toHaveCSS('opacity','0');await page.getByRole('button',{name:'设置',exact:true}).focus();await page.keyboard.press('Tab');await expect(left).toBeFocused();await expect(left).toHaveCSS('opacity','1');
})


test('sidebar navigation keeps icons and trash above the document tree',async({page})=>{
 await page.goto('/');const sidebar=page.locator('.sidebar');await expect(sidebar.locator('.sidebar-nav')).toHaveText(['工作台','文献库','关系图','回收站','设置']);await expect(sidebar.locator('.sidebar-nav svg')).toHaveCount(5);await expect(sidebar.locator('.section-label svg')).toHaveCount(1);const trash=sidebar.getByRole('button',{name:'回收站',exact:true});expect(await trash.evaluate(el=>Boolean(el.compareDocumentPosition(document.querySelector('.section-label')!)&Node.DOCUMENT_POSITION_FOLLOWING))).toBe(true);await trash.click();await expect(page.locator('main h1')).toHaveText('回收站');await expect(trash).toHaveAttribute('aria-current','page');
})


test('trash supports search, multi-select, cancellation and permanent deletion',async({page})=>{
 await page.goto('/');for(const title of ['批量删除甲','批量删除乙','保留回收站']){await page.getByRole('button',{name:'＋ 新建文档',exact:true}).click();await expect(page.getByLabel('文档标题')).toHaveValue('未命名');await page.getByLabel('文档标题').fill(title);await docMenu(page,title);page.once('dialog',dialog=>dialog.accept());await page.getByRole('menuitem',{name:'删除',exact:true}).click()}await page.getByRole('button',{name:'回收站',exact:true}).click();const rows=page.locator('.trash-table tbody tr');await expect(rows).toHaveCount(3);await expect(rows.first().locator('time')).toHaveAttribute('datetime',/\d{4}-/);await page.getByLabel('搜索回收站').fill('批量删除');await expect(rows).toHaveCount(2);await page.getByLabel('全选当前结果').check();page.once('dialog',dialog=>dialog.dismiss());await page.getByRole('button',{name:'彻底删除（2）'}).click();await expect(rows).toHaveCount(2);page.once('dialog',dialog=>dialog.accept());await page.getByRole('button',{name:'彻底删除（2）'}).click();await expect(rows).toHaveCount(0);await page.getByLabel('搜索回收站').clear();await expect(rows).toHaveCount(1);await expect(rows.first()).toContainText('保留回收站');await page.reload();await page.getByRole('button',{name:'回收站',exact:true}).click();await expect(rows).toHaveCount(1);await rows.first().getByRole('button',{name:'恢复'}).click();await expect(page.getByText('回收站为空')).toBeVisible()
})


test('single document export retains display and inline formulas',async({page})=>{
 await page.goto('/');await page.getByRole('button',{name:'＋ 新建文档',exact:true}).click();await page.getByLabel('文档标题').fill('公式导出');const editor=page.locator('.bn-editor[contenteditable="true"]');await editor.click();const content='正文 $q$\n\n$$\nq=k\n$$';await editor.evaluate((el,text)=>{const data=new DataTransfer();data.setData('text/plain',text);el.dispatchEvent(new ClipboardEvent('paste',{clipboardData:data,bubbles:true,cancelable:true}))},content);await expect(editor.locator('.formula-block')).toHaveAttribute('data-latex','q=k');await docMenu(page,'公式导出');await page.getByRole('menuitem',{name:'导出',exact:true}).click();await expect(page.getByRole('menuitem',{name:'Markdown',exact:true})).toBeVisible();const event=page.waitForEvent('download');await page.getByRole('menuitem',{name:'Markdown',exact:true}).click();const fs=await import('node:fs/promises');const markdown=await fs.readFile((await (await event).path())!,'utf8');expect(markdown).toContain('$q$');expect(markdown).toContain('$$\nq=k\n$$');
})


test('theme and language settings persist and apply throughout the workspace',async({page})=>{
 await page.goto('/');await page.getByRole('button',{name:'设置',exact:true}).click();await expect(page.getByRole('heading',{name:'主题',exact:true})).toBeVisible();await expect(page.getByRole('heading',{name:'语言',exact:true})).toBeVisible();await expect(page.getByText('选择文件',{exact:true})).toBeVisible();await expect(page.getByText('未选择文件',{exact:true})).toBeVisible();await page.getByLabel('当前主题').selectOption('dark');await expect(page.locator('html')).toHaveAttribute('data-theme','dark');await expect(page.locator('.brand img')).toHaveAttribute('src','/nexus-dark.png');await page.getByLabel('显示语言').selectOption('en');await expect(page.getByRole('heading',{name:'Settings'})).toBeVisible();await expect(page.getByRole('heading',{name:'Theme',exact:true})).toBeVisible();await expect(page.getByRole('heading',{name:'Language',exact:true})).toBeVisible();await expect(page.getByText('Choose file',{exact:true})).toBeVisible();await expect(page.getByText('No file chosen',{exact:true})).toBeVisible();await expect(page.getByLabel('Current theme')).toHaveValue('dark');await expect(page.getByRole('button',{name:'Export JSON backup'})).toBeVisible();const picker=page.waitForEvent('filechooser');await page.getByText('Choose file',{exact:true}).click();await (await picker).setFiles({name:'invalid.json',mimeType:'application/json',buffer:Buffer.from('{"schemaVersion":2,"documents":[]}')});await expect(page.getByRole('alert')).toContainText('Restore failed');await page.getByRole('button',{name:'Close',exact:true}).click();await expect(page.getByRole('button',{name:'Workspace',exact:true})).toBeVisible();await page.reload();await page.getByRole('button',{name:'Settings',exact:true}).click();await expect(page.getByLabel('Display language')).toHaveValue('en');await expect(page.getByLabel('Current theme')).toHaveValue('dark');await expect(page.locator('html')).toHaveAttribute('lang','en');await page.getByRole('button',{name:'＋ New document',exact:true}).click();await expect(page.getByLabel('Document title')).toHaveValue('Untitled');await page.getByLabel('Document title').fill('Language test');const editor=page.locator('.bn-editor[contenteditable="true"]');await editor.click();await page.keyboard.insertText('Editor text');await page.keyboard.press('Shift+Home');await expect(page.getByRole('button',{name:'Bold',exact:true})).toBeVisible();await page.getByRole('button',{name:'Bold',exact:true}).click();await expect(editor.locator('strong')).toHaveText('Editor text');await page.getByRole('button',{name:'Literature',exact:true}).click();await expect(page.getByRole('heading',{name:'Literature'})).toBeVisible();await expect(page.getByRole('button',{name:'Add literature'})).toBeVisible();await page.getByRole('button',{name:'Graph',exact:true}).click();await expect(page.getByRole('heading',{name:'Graph'})).toBeVisible();await page.getByRole('button',{name:'Trash',exact:true}).click();await expect(page.getByLabel('Search trash')).toBeVisible();await page.getByRole('button',{name:'Settings',exact:true}).click();await page.getByLabel('Display language').selectOption('zh');await expect(page.getByRole('heading',{name:'设置'})).toBeVisible();await page.getByLabel('当前主题').selectOption('light');await expect(page.locator('html')).toHaveAttribute('data-theme','light');await expect(page.locator('.brand img')).toHaveAttribute('src','/nexus-light.png');
})


test('trash displays all levels of a deleted document batch and restores or removes them together',async({page})=>{
 await page.goto('/');await page.getByRole('button',{name:'＋ 新建文档',exact:true}).click();await page.getByLabel('文档标题').fill('层级父');const child=async(parent:string,title:string)=>{const row=page.locator('.tree-row').filter({has:page.getByRole('button',{name:parent,exact:true})});await row.hover();await row.getByRole('button',{name:`新建 ${parent} 的子文档`}).click();await expect(page.getByLabel('文档标题')).toHaveValue('未命名');await page.getByLabel('文档标题').fill(title)};await child('层级父','层级子');await child('层级子','层级孙');const removeParent=async()=>{await docMenu(page,'层级父');page.once('dialog',dialog=>dialog.accept());await page.getByRole('menuitem',{name:'删除',exact:true}).click();await page.getByRole('button',{name:'回收站',exact:true}).click()};await removeParent();const rows=page.locator('.trash-table tbody tr');await expect(rows).toHaveCount(3);for(const row of await rows.all()){const bottoms=await row.locator('td').evaluateAll(cells=>cells.map(cell=>cell.getBoundingClientRect().bottom));expect(Math.max(...bottoms)-Math.min(...bottoms)).toBeLessThan(1)}await expect(rows.nth(0)).toContainText('层级父');await expect(rows.nth(1)).toContainText('层级子');await expect(rows.nth(2)).toContainText('层级孙');await expect(rows.nth(1)).toContainText('随父文档删除');expect(parseFloat(await rows.nth(2).locator('.trash-name').evaluate(el=>getComputedStyle(el).paddingLeft))).toBeGreaterThan(parseFloat(await rows.nth(1).locator('.trash-name').evaluate(el=>getComputedStyle(el).paddingLeft)));await page.getByLabel('搜索回收站').fill('层级孙');await expect(rows).toHaveCount(3);await rows.first().getByRole('button',{name:'恢复'}).click();await expect(page.locator('.sidebar').getByRole('button',{name:'层级孙',exact:true})).toBeVisible();await removeParent();await expect(rows).toHaveCount(3);await page.getByLabel('选择 层级父').check();page.once('dialog',dialog=>dialog.accept());await page.getByRole('button',{name:'彻底删除（1）'}).click();await expect(page.getByText('回收站为空')).toBeVisible();await page.getByRole('button',{name:'设置',exact:true}).click();const event=page.waitForEvent('download');await page.getByRole('button',{name:'导出 JSON 备份'}).click();const fs=await import('node:fs/promises');const backup=JSON.parse(await fs.readFile((await (await event).path())!,'utf8'));expect(backup.documents.filter((d:{title:string})=>['层级父','层级子','层级孙'].includes(d.title))).toHaveLength(0)
})


test('backup reminders persist and browser downloads are not falsely marked as saved',async({page})=>{
 await page.goto('/');await page.getByRole('button',{name:'设置',exact:true}).click();await expect(page.getByText('尚无已确认备份')).toBeVisible();await page.getByLabel('备份提醒').selectOption('7');await expect(page.getByLabel('备份提醒')).toHaveValue('7');const event=page.waitForEvent('download');await page.getByRole('button',{name:'导出 JSON 备份'}).click();await event;await expect(page.getByRole('status')).toContainText('浏览器已发起下载，请确认文件已保存。');await expect(page.getByText('尚无已确认备份')).toBeVisible();await page.evaluate(async()=>{const request=indexedDB.open('nexus-web');const db=await new Promise<IDBDatabase>((resolve,reject)=>{request.onsuccess=()=>resolve(request.result);request.onerror=()=>reject(request.error)});await new Promise<void>((resolve,reject)=>{const tx=db.transaction('settings','readwrite');tx.objectStore('settings').put({key:'backup.reminderSince',value:'2020-01-01T00:00:00.000Z'});tx.oncomplete=()=>resolve();tx.onerror=()=>reject(tx.error)});db.close()});await page.reload();await expect(page.getByText('建议备份本地数据')).toBeVisible();await page.getByRole('button',{name:'备份提醒关闭'}).click();await expect(page.getByText('建议备份本地数据')).toBeHidden();await page.getByRole('button',{name:'设置',exact:true}).click();await expect(page.getByLabel('备份提醒')).toHaveValue('7');await page.getByLabel('备份提醒').selectOption('0');await page.reload();await page.getByRole('button',{name:'设置',exact:true}).click();await expect(page.getByLabel('备份提醒')).toHaveValue('0');await expect(page.getByText('建议备份本地数据')).toBeHidden()
})


test('long mixed document survives undo, navigation, offline edit and reload',async({page,context})=>{
 await page.goto('/');await page.getByRole('button',{name:'＋ 新建文档',exact:true}).click();await page.getByLabel('文档标题').fill('混排稳定性');const editor=page.locator('.bn-editor[contenteditable="true"]');await editor.click();const paragraphs=Array.from({length:70},(_,i)=>`段落 ${i+1} 交通网络数据与路径优化。`).join('\n\n');const text=`# 混排记录\n\n${paragraphs}\n\n流量 $q$\n\n$$\nq=k\\cdot v\n$$\n\n\`\`\`text\nconst flow = density * speed\n\`\`\`\n\n| 项目 | 数值 |\n| --- | --- |\n| 流量 | 42 |`;await editor.evaluate((el,value)=>{const data=new DataTransfer();data.setData('text/plain',value);el.dispatchEvent(new ClipboardEvent('paste',{clipboardData:data,bubbles:true,cancelable:true}))},text);await expect(editor.locator('.formula-block')).toHaveAttribute('data-latex','q=k\\cdot v');await expect(editor.locator('.inline-math')).toHaveCount(1);await expect(editor.locator('pre')).toContainText('density * speed');await expect(editor.locator('table')).toContainText('42');await expect(editor).toContainText('段落 70');await editor.locator('p').first().click();await page.keyboard.press('End');await page.keyboard.insertText('撤销标记');await page.keyboard.press('Control+z');await expect(editor).not.toContainText('撤销标记');await page.getByRole('button',{name:'工作台',exact:true}).click();await page.locator('.sidebar').getByRole('button',{name:'混排稳定性',exact:true}).click();await expect(editor).toContainText('段落 70');await context.setOffline(true);await editor.locator('p').first().click();await page.keyboard.press('End');await page.keyboard.insertText('离线编辑');await expect(page.locator('.save-status')).toContainText('已保存');await context.setOffline(false);await page.reload();await expect(editor).toContainText('离线编辑');await expect(editor.locator('.formula-block')).toHaveAttribute('data-latex','q=k\\cdot v');await expect(editor.locator('.inline-math')).toHaveCount(1);await expect(editor.locator('pre')).toContainText('density * speed');await expect(editor.locator('table')).toContainText('42');await expect(editor).toContainText('段落 70');await context.setOffline(false)
})


test('restore a child subtree independently without restoring its parent',async({page})=>{
 await page.goto('/');await page.getByRole('button',{name:'＋ 新建文档',exact:true}).click();await page.getByLabel('文档标题').fill('恢复父');const child=async(parent:string,title:string)=>{const row=page.locator('.tree-row').filter({has:page.getByRole('button',{name:parent,exact:true})});await row.hover();await row.getByRole('button',{name:`新建 ${parent} 的子文档`}).click();await expect(page.getByLabel('文档标题')).toHaveValue('未命名');await page.getByLabel('文档标题').fill(title)};await child('恢复父','恢复子');await child('恢复子','恢复孙');await docMenu(page,'恢复父');page.once('dialog',dialog=>dialog.accept());await page.getByRole('menuitem',{name:'删除',exact:true}).click();await page.getByRole('button',{name:'回收站',exact:true}).click();const rows=page.locator('.trash-table tbody tr');await expect(rows).toHaveCount(3);page.once('dialog',dialog=>dialog.dismiss());await rows.nth(1).getByRole('button',{name:'恢复'}).click();await expect(rows).toHaveCount(3);page.once('dialog',dialog=>dialog.accept());await rows.nth(1).getByRole('button',{name:'恢复'}).click();await expect(rows).toHaveCount(1);await expect(rows.first()).toContainText('恢复父');await expect(page.locator('.sidebar').getByRole('button',{name:'恢复子',exact:true})).toBeVisible();await expect(page.locator('.sidebar').getByRole('button',{name:'恢复孙',exact:true})).toBeVisible();await page.reload();await expect(page.locator('.sidebar').getByRole('button',{name:'恢复子',exact:true})).toBeVisible();await page.getByRole('button',{name:'回收站',exact:true}).click();await expect(rows).toHaveCount(1);await page.getByLabel('选择 恢复父').check();page.once('dialog',dialog=>dialog.accept());await page.getByRole('button',{name:'彻底删除（1）'}).click();await expect(page.getByText('回收站为空')).toBeVisible();await expect(page.locator('.sidebar').getByRole('button',{name:'恢复孙',exact:true})).toBeVisible()
})
