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
 await page.goto('/tests/ui-history.html');const dialog=page.getByRole('dialog',{name:'历史版本'});await expect(dialog).toBeVisible();await dialog.locator('.history-version').first().click();await expect(dialog.locator('.history-preview')).toContainText('开始使用');await dialog.getByRole('button',{name:'恢复此版本'}).click();const confirm=page.getByRole('dialog',{name:'确认操作'});await expect(confirm).toContainText('历史记录会保留');await expect(confirm).toContainText('若保存失败，恢复仍会继续并提示');await expect(confirm).toContainText('手动保存');const confirmation=await confirm.locator('#nexus-dialog-message').textContent();expect(confirmation).toContain('\n');expect(confirmation).not.toContain('\\n');await confirm.getByRole('button',{name:'确定'}).click();await expect(dialog).toHaveCount(0);await expect(page.getByRole('status')).toContainText('开始使用')
})

test('history panel reports a concurrent restore conflict',async({page})=>{
 await page.goto('/tests/ui-history.html?conflict=1');const dialog=page.getByRole('dialog',{name:'历史版本'});await dialog.locator('.history-version').first().click();await expect(dialog.locator('.history-preview')).toContainText('开始使用');await dialog.getByRole('button',{name:'恢复此版本'}).click();await page.getByRole('dialog',{name:'确认操作'}).getByRole('button',{name:'确定'}).click();await expect(dialog.getByRole('alert')).toContainText('文档已发生变化');await expect(dialog).toBeVisible()
})

test('application opens history from the editor and saves a manual version',async({page})=>{
 await page.goto('/');await page.locator('.tree-title').getByText('欢迎使用 Nexus',{exact:true}).click();await expect(page.getByLabel('文档标题')).toHaveValue('欢迎使用 Nexus');await page.locator('.document-more summary').click();await page.getByRole('button',{name:'历史版本'}).click()
 const dialog=page.getByRole('dialog',{name:'历史版本'});await expect(dialog).toBeVisible();await dialog.getByLabel('版本保留规则').click();await expect(dialog).toContainText('每篇最多 100 个版本');await expect(dialog).toContainText('最多保留 90 天');await expect(dialog).toContainText('256 MiB');await expect(dialog).toContainText('手动版本也可能被删除');await dialog.getByRole('button',{name:'保存版本'}).click();await expect(dialog.getByRole('status')).toContainText('版本已保存');await dialog.locator('.history-version').first().click();await expect(dialog.locator('.history-preview')).toContainText('开始使用');await dialog.getByRole('button',{name:'关闭'}).click();await expect(dialog).toHaveCount(0)
})

test('test shell does not expose workspace backup or database switching',async({page})=>{
 await page.goto('/');await page.getByRole('button',{name:'更多',exact:true}).click();await page.getByRole('menuitem',{name:'设置',exact:true}).click()
 await expect(page.getByLabel('恢复 JSON 备份')).toHaveCount(0);await expect(page.getByRole('button',{name:'连接已有数据库'})).toHaveCount(0);await expect(page.getByRole('button',{name:'保存快照'})).toHaveCount(0)
})

test('creating a document records the version of the document being left',async({page})=>{
 await page.goto('/');await page.locator('.tree-title').getByText('欢迎使用 Nexus',{exact:true}).click()
 const editor=page.locator('.bn-editor[contenteditable="true"]');await editor.fill('离开前的历史正文');await expect(page.getByText('已保存',{exact:true})).toBeVisible()
 await page.locator('.document-more summary').click();await page.getByRole('button',{name:'历史版本'}).click();const first=page.getByRole('dialog',{name:'历史版本'});await expect(first).toContainText('自动');await first.getByRole('button',{name:'关闭'}).click()
 await page.getByLabel('文档标题').fill('切换前修改标题')
 await page.getByRole('button',{name:'＋ 新建',exact:true}).click();await page.getByRole('menu',{name:'新建'}).getByRole('menuitem',{name:'文档'}).click();await expect(page.getByLabel('文档标题')).toHaveValue('未命名')
 await page.locator('.tree-title').getByText('切换前修改标题',{exact:true}).click();await page.locator('.document-more summary').click();await page.getByRole('button',{name:'历史版本'}).click();const dialog=page.getByRole('dialog',{name:'历史版本'});await expect(dialog).toContainText('切换文档')
})

test('automatic history failure is visible and a later edit retries',async({page})=>{
 await page.goto('/');await page.locator('.tree-title').getByText('欢迎使用 Nexus',{exact:true}).click()
 await page.evaluate(async()=>{const load=new Function('path','return import(path)') as (path:string)=>Promise<typeof import('../src/data/testRepository')>;const repo=await load('/src/data/testRepository.ts');repo.setHistoryFailure(true)})
 const editor=page.locator('.bn-editor[contenteditable="true"]');await editor.fill('失败时的正文');await expect(page.getByRole('alert')).toContainText('历史版本未保存')
 await page.evaluate(async()=>{const load=new Function('path','return import(path)') as (path:string)=>Promise<typeof import('../src/data/testRepository')>;const repo=await load('/src/data/testRepository.ts');repo.setHistoryFailure(false)})
 await editor.fill('重试后的正文');await expect(page.getByRole('alert')).toHaveCount(0);await page.locator('.document-more summary').click();await page.getByRole('button',{name:'历史版本'}).click();const dialog=page.getByRole('dialog',{name:'历史版本'});await expect(dialog).toContainText('自动')
})

test('history failure on one document is not cleared by another document save',async({page})=>{
 await page.goto('/');await page.locator('.tree-title').getByText('欢迎使用 Nexus',{exact:true}).click()
 await page.evaluate(async()=>{const load=new Function('path','return import(path)') as (path:string)=>Promise<typeof import('../src/data/testRepository')>;const repo=await load('/src/data/testRepository.ts');repo.setHistoryFailure(true)})
 const editor=page.locator('.bn-editor[contenteditable="true"]');await editor.fill('第一篇文章的历史失败');await expect(page.getByRole('alert')).toContainText('历史版本未保存')
 await page.locator('.tree-title').getByText('文献阅读笔记',{exact:true}).click()
 await page.evaluate(async()=>{const load=new Function('path','return import(path)') as (path:string)=>Promise<typeof import('../src/data/testRepository')>;const repo=await load('/src/data/testRepository.ts');repo.setHistoryFailure(false)})
 await editor.fill('第二篇文章正常保存');await expect(page.getByRole('alert')).toContainText('历史版本未保存')
})

test('workspace generation change shows a blocking stale overlay',async({page})=>{
 await page.goto('/');await expect(page.getByRole('button',{name:'工作台',exact:true})).toBeVisible()
 await page.evaluate(()=>{const key='nexus-ui-shell-v1';const raw=localStorage.getItem(key);if(!raw)throw Error('missing test state');const data=JSON.parse(raw) as {settings:Record<string,string>};data.settings['workspace.generation']='2';localStorage.setItem(key,JSON.stringify(data))})
 await page.evaluate(()=>window.dispatchEvent(new Event('focus')))
 const overlay=page.getByRole('alertdialog',{name:'工作区需要重新加载'});await expect(overlay).toBeVisible();await expect(overlay.getByRole('button',{name:'下载当前未保存正文'})).toBeVisible();await expect(overlay.getByRole('button',{name:'重新加载工作区'})).toBeVisible()
 await overlay.getByRole('button',{name:'重新加载工作区'}).click();await expect(page.getByRole('button',{name:'工作台',exact:true})).toBeVisible();await expect(page.getByRole('alertdialog',{name:'工作区需要重新加载'})).toHaveCount(0)
})

test('title-only edit records an automatic history version',async({page})=>{
 await page.goto('/');await page.locator('.tree-title').getByText('欢迎使用 Nexus',{exact:true}).click()
 await page.getByLabel('文档标题').fill('仅标题修改');await expect(page.getByText('已保存',{exact:true})).toBeVisible()
 await page.locator('.document-more summary').click();await page.getByRole('button',{name:'历史版本'}).click();const dialog=page.getByRole('dialog',{name:'历史版本'});await expect(dialog).toContainText('自动');await dialog.locator('.history-version').first().click();await expect(dialog.locator('.history-paper h3')).toHaveText('仅标题修改')
})

test('deleting the current document does not create a false history error',async({page})=>{
 await page.goto('/');await page.locator('.tree-title').getByText('欢迎使用 Nexus',{exact:true}).click();await expect(page.getByLabel('文档标题')).toHaveValue('欢迎使用 Nexus')
 await page.getByRole('button',{name:'欢迎使用 Nexus的操作'}).click();await page.getByRole('menu').getByRole('menuitem',{name:'删除'}).click();await page.getByRole('dialog',{name:'确认操作'}).getByRole('button',{name:'确定'}).click()
 await expect(page.locator('.tree-title').getByText('欢迎使用 Nexus',{exact:true})).toHaveCount(0);await expect(page.getByRole('alert')).toHaveCount(0)
 await page.reload();await expect(page.getByRole('alert')).toHaveCount(0);await expect(page.locator('.tree-title').getByText('欢迎使用 Nexus',{exact:true})).toHaveCount(0)
})

test('reopening the current document keeps unsaved text when switching immediately',async({page})=>{
 await page.goto('/');const welcome=page.locator('.tree-title').getByText('欢迎使用 Nexus',{exact:true});await welcome.click();await expect(page.getByLabel('文档标题')).toHaveValue('欢迎使用 Nexus')
 await welcome.click();await expect(page.getByLabel('文档标题')).toHaveValue('欢迎使用 Nexus')
 const editor=page.locator('.bn-editor[contenteditable="true"]');await editor.fill('重开后立即切换的未保存正文')
 await page.locator('.tree-title').getByText('文献阅读笔记',{exact:true}).click();await expect(page.getByLabel('文档标题')).toHaveValue('文献阅读笔记')
 await welcome.click();await expect(page.getByLabel('文档标题')).toHaveValue('欢迎使用 Nexus');await expect(editor).toContainText('重开后立即切换的未保存正文')
})


test('document toolbar groups editing and view controls',async({page})=>{
 await page.goto('/');await page.locator('.tree-title').getByText('欢迎使用 Nexus',{exact:true}).click()
 const toolbar=page.locator('.document-toolbar');await expect(toolbar.getByLabel('文档路径')).toContainText('知识库');await expect(toolbar.locator('.save-status-chip')).toBeVisible()
 const editor=page.locator('.bn-editor[contenteditable="true"]');await editor.click();await page.keyboard.type('abc');await toolbar.getByRole('button',{name:'撤销'}).click();await expect(editor).not.toContainText('abc');await toolbar.getByRole('button',{name:'重做'}).click();await expect(editor).toContainText('abc')
 await toolbar.getByRole('button',{name:'专注模式'}).click();await expect(page.locator('.sidebar')).toHaveCount(0);await toolbar.getByRole('button',{name:'退出专注模式'}).click();await expect(page.locator('.sidebar')).toBeVisible()
})

test('history preview keeps recovery action visible on a narrow window',async({page},testInfo)=>{
 await page.setViewportSize({width:520,height:520});await page.goto('/tests/ui-history.html');const dialog=page.getByRole('dialog',{name:'历史版本'});await dialog.locator('.history-version').first().click();await expect(dialog.getByText('只读预览')).toBeVisible();await expect(dialog.locator('.history-paper h3')).toHaveText('欢迎使用 Nexus');const restore=dialog.getByRole('button',{name:'恢复此版本'});await expect(restore).toBeVisible();const box=await restore.boundingBox();expect(box).not.toBeNull();expect(box!.x+box!.width).toBeLessThanOrEqual(520);expect(box!.y+box!.height).toBeLessThanOrEqual(520);await page.screenshot({path:testInfo.outputPath('history-layout.png')})
})

test('recovery center checks local records before allowing restore',async({page})=>{
 await page.goto('/tests/ui-recovery.html');const dialog=page.getByRole('dialog',{name:'恢复数据'});await dialog.getByRole('button',{name:/从本地恢复记录恢复/}).click();await expect(dialog.getByRole('button',{name:/原始救援文件/})).toBeDisabled();await dialog.getByRole('button',{name:/bad.nexus/}).click();await expect(dialog.getByRole('alert')).toContainText('文件损坏');await expect(dialog.getByRole('button',{name:'继续恢复'})).toHaveCount(0);await dialog.getByRole('button',{name:/good.nexus/}).click();await expect(dialog.getByText('完整性校验通过')).toBeVisible();await dialog.getByRole('button',{name:'继续恢复'}).click();await expect(page.getByRole('status')).toHaveText('D:\\data\\good.nexus')
})
test('recovery center preserves distinct previous and rescue actions',async({page})=>{
 await page.goto('/tests/ui-recovery.html');let dialog=page.getByRole('dialog',{name:'恢复数据'});await dialog.getByRole('button',{name:/从本地恢复记录恢复/}).click();await dialog.getByRole('button',{name:/上一次数据库/}).click();await expect(dialog.getByText('无完整性校验清单')).toBeVisible();await dialog.getByRole('button',{name:'继续恢复'}).click();await expect(page.getByRole('status')).toHaveText('previous');await page.getByRole('button',{name:'打开救援'}).click();dialog=page.getByRole('dialog',{name:'数据救援'});await expect(dialog).toContainText('不包含任何文档历史');await expect(dialog).toContainText('未经校验');await dialog.getByRole('button',{name:'创建备份'}).click();await expect(page.getByRole('status')).toHaveText('without-history')
})

test('damaged recovery registry does not block inspecting a local backup',async({page})=>{
 await page.goto('/tests/ui-recovery.html?registry-error=1');const dialog=page.getByRole('dialog',{name:'恢复数据'});await dialog.getByRole('button',{name:/从本地恢复记录恢复/}).click();await expect(dialog.getByRole('alert')).toContainText('自动清理已停止');await expect(dialog.getByRole('button',{name:/good.nexus/})).toContainText('登记状态不可用');await dialog.getByRole('button',{name:/good.nexus/}).click();await expect(dialog.getByRole('button',{name:'继续恢复'})).toBeVisible()
})


test('history restoration prevents closing until the request finishes',async({page})=>{
 await page.goto('/tests/ui-history.html?delay=1');const dialog=page.getByRole('dialog',{name:'历史版本'});await dialog.locator('.history-version').first().click();await dialog.getByRole('button',{name:'恢复此版本'}).click();await page.getByRole('dialog',{name:'确认操作'}).getByRole('button',{name:'确定'}).click();await expect.poll(()=>page.evaluate(()=>typeof (window as unknown as {finishHistoryRestore?:unknown}).finishHistoryRestore)).toBe('function');await expect(dialog.getByRole('button',{name:'关闭'})).toBeDisabled();await page.keyboard.press('Escape');await expect(dialog).toBeVisible();await page.locator('.history-overlay').click({position:{x:2,y:2},force:true});await expect(dialog).toBeVisible();await page.evaluate(()=>(window as unknown as {finishHistoryRestore:()=>void}).finishHistoryRestore());await expect(dialog).toHaveCount(0)
})


test('delayed history restore blocks navigation until editor state is consistent',async({page})=>{
 await page.goto('/');const welcome=page.locator('.tree-title').getByText('欢迎使用 Nexus',{exact:true});await welcome.click();await expect(page.getByLabel('文档标题')).toHaveValue('欢迎使用 Nexus');await page.locator('.document-more summary').click();await page.getByRole('button',{name:'历史版本'}).click();let dialog=page.getByRole('dialog',{name:'历史版本'});await dialog.getByRole('button',{name:'保存版本'}).click();await expect(dialog.getByRole('status')).toContainText('版本已保存');await dialog.getByRole('button',{name:'关闭'}).click();const editor=page.locator('.bn-editor[contenteditable="true"]');await editor.fill('恢复前的内容');await expect(page.getByText('已保存',{exact:true})).toBeVisible();await page.evaluate(async()=>{const repo=await import('/src/data/testRepository.ts');repo.setHistoryRestoreWait(new Promise<void>(resolve=>{(window as unknown as {finishAppHistoryRestore:()=>void}).finishAppHistoryRestore=resolve}))});await page.locator('.document-more summary').click();await page.getByRole('button',{name:'历史版本'}).click();dialog=page.getByRole('dialog',{name:'历史版本'});await dialog.locator('.history-version').last().click();await dialog.getByRole('button',{name:'恢复此版本'}).click();await page.getByRole('dialog',{name:'确认操作'}).getByRole('button',{name:'确定'}).click();await expect(page.locator('.navigation-overlay')).toBeVisible();await page.locator('.tree-title').getByText('文献阅读笔记',{exact:true}).evaluate(element=>(element as HTMLElement).click());await expect(page.getByLabel('文档标题')).toHaveValue('欢迎使用 Nexus');await page.evaluate(()=>(window as unknown as {finishAppHistoryRestore:()=>void}).finishAppHistoryRestore());await expect(dialog).toHaveCount(0);await expect(page.getByLabel('文档标题')).toHaveValue('欢迎使用 Nexus');await expect(editor).toContainText('开始使用');await page.locator('.tree-title').getByText('文献阅读笔记',{exact:true}).click();await expect(page.getByLabel('文档标题')).toHaveValue('文献阅读笔记');await expect(editor).not.toContainText('恢复前的内容')
})

test('search dialog stays above relation graph controls',async({page})=>{
 await page.goto('/');await page.getByRole('button',{name:'关系图',exact:true}).click();await page.keyboard.press('Control+k');const input=page.getByPlaceholder('搜索文档');await expect(input).toBeVisible();const topmost=await input.evaluate(element=>{const rect=element.getBoundingClientRect();return document.elementFromPoint(rect.x+rect.width/2,rect.y+rect.height/2)===element});expect(topmost).toBe(true);await input.fill('交通');await expect(page.getByRole('dialog').getByRole('button',{name:/交通工程/}).first()).toBeVisible()
})

test('nested export preserves mixed hierarchy, references and embedded images',async({page})=>{
 await page.goto('/')
 const result=await page.evaluate(async()=>{const load=new Function('path','return import(path)') as (path:string)=>Promise<typeof import('../src/data/exportTree')>;const {buildTreeExport}=await load('/src/data/exportTree.ts');const base={favorite:false,createdAt:'',updatedAt:'',deletedAt:null,deletionBatch:null,revision:0,text:'',body:[],order:0};const nodes=[{...base,id:'root',parentId:null,title:'科研',kind:'folder' as const},{...base,id:'plan',parentId:'root',title:'研究计划',kind:'document' as const,body:[{type:'paragraph',content:[{type:'docRef',props:{targetId:'child',label:'实验记录'}},{type:'docRef',props:{targetId:'outside',label:'外部'}}]},{type:'image',props:{url:'data:image/png;base64,aGVsbG8='}}]},{...base,id:'child',parentId:'plan',title:'实验记录',kind:'document' as const},{...base,id:'dup',parentId:'root',title:'研究计划',order:1,kind:'folder' as const}];return buildTreeExport('root',nodes,async id=>nodes.find(x=>x.id===id))})
 const paths=result.entries.map(e=>e.path.join('/'));expect(paths).toContain('研究计划.md');expect(paths).toContain('研究计划/实验记录.md');expect(paths).toContain('研究计划 (2)');expect(paths).toContain('assets/附件-1.png');const md=result.entries.find(e=>e.path.join('/')==='研究计划.md')?.content??'';expect(md).toContain('[实验记录](%E7%A0%94%E7%A9%B6%E8%AE%A1%E5%88%92/%E5%AE%9E%E9%AA%8C%E8%AE%B0%E5%BD%95.md)');expect(md).toContain('[[外部]]');expect(md).toContain('assets/');expect(result.missing).toEqual(['外部'])
})

test('document and folder menus rename documents and expose Markdown export format',async({page})=>{
 await page.goto('/');const sidebar=page.locator('.sidebar');const doc=sidebar.locator('.tree-row').filter({has:page.getByRole('button',{name:'交通工程',exact:true})});await doc.getByRole('button',{name:'交通工程',exact:true}).click();await expect(page.getByLabel('文档标题')).toHaveValue('交通工程');await doc.click({button:'right'});await page.getByRole('menuitem',{name:'重命名',exact:true}).click();const dialog=page.getByRole('dialog',{name:'重命名文档'});await dialog.getByLabel('文档名称').fill('重命名验收');await dialog.getByRole('button',{name:'确认'}).click();await expect(dialog).toHaveCount(0);await expect(page.getByLabel('文档标题')).toHaveValue('重命名验收');await page.getByLabel('文档标题').fill('重命名后继续编辑');await expect(page.getByText('已保存',{exact:true})).toBeVisible();await page.reload();await expect(page.getByLabel('文档标题')).toHaveValue('重命名后继续编辑');const row=sidebar.locator('.tree-row').filter({has:page.getByRole('button',{name:'重命名后继续编辑',exact:true})});await row.hover();await row.getByRole('button',{name:'重命名后继续编辑的操作'}).click();await page.getByRole('menuitem',{name:'导出',exact:true}).click();await expect(page.getByRole('menuitem',{name:'Markdown',exact:true})).toBeVisible();await expect(page.getByRole('menuitem',{name:'嵌套导出'})).toHaveCount(0);await page.keyboard.press('Escape');await page.getByRole('button',{name:'＋ 新建',exact:true}).click();await page.getByRole('menu',{name:'新建'}).getByRole('menuitem',{name:'目录',exact:true}).click();await page.getByLabel('目录名称').fill('目录格式测试');await page.getByRole('dialog',{name:'新建'}).getByRole('button',{name:'确认'}).click();const folder=sidebar.locator('.tree-row').filter({has:page.getByRole('button',{name:'目录格式测试',exact:true})});await folder.hover();await folder.getByRole('button',{name:'目录格式测试的操作'}).click();await page.getByRole('menuitem',{name:'导出',exact:true}).click();await expect(page.getByRole('menuitem',{name:'Markdown',exact:true})).toBeVisible()
})

test('history compares two versions without changing the document',async({page})=>{
 await page.goto('/tests/ui-history.html');const dialog=page.getByRole('dialog',{name:'历史版本'});await dialog.getByRole('button',{name:'保存版本'}).click();await expect(dialog.locator('.history-version')).toHaveCount(2);await dialog.locator('.history-version').first().click();await expect(dialog.locator('.history-preview')).toContainText('修改后的内容');await dialog.getByLabel('选择对比版本').selectOption({index:1});await expect(dialog.locator('.history-diff-line.added')).toContainText('修改后的内容');await expect(dialog.locator('.history-diff-line.removed').first()).toBeVisible();await dialog.getByLabel('选择对比版本').selectOption('');await expect(dialog.locator('.history-paper')).toContainText('修改后的内容')
})

test('literature PDF link is retained on edit and can be unlinked',async({page})=>{
 await page.goto('/');await page.evaluate(async()=>{const repo=await import('/src/data/testRepository.ts');const item=(await repo.listLiterature())[0];await repo.upsertLiterature({...item,pdfPath:String.raw`C:\Papers\demo.pdf`},1)});await page.getByRole('button',{name:'文献库',exact:true}).click();const row=page.locator('tr').filter({hasText:'演示占位文献 1'});await expect(row.getByRole('button',{name:'打开 PDF'})).toBeVisible();await row.getByRole('button',{name:'演示占位文献 1的操作'}).click();await page.getByRole('menuitem',{name:'编辑'}).click();const drawer=page.getByRole('dialog',{name:'编辑文献'});await expect(drawer).toContainText('PDF 文件不包含在工作区备份中');await drawer.getByLabel('文献作者').fill('修改作者');await drawer.getByRole('button',{name:'保存文献'}).click();await expect(row.getByRole('button',{name:'打开 PDF'})).toBeVisible();await row.getByRole('button',{name:'演示占位文献 1的操作'}).click();await page.getByRole('menuitem',{name:'编辑'}).click();await drawer.getByRole('button',{name:'解除关联'}).click();await drawer.getByRole('button',{name:'保存文献'}).click();await expect(row.getByRole('button',{name:'打开 PDF'})).toHaveCount(0)
})
