import { test, expect } from '@playwright/test'
test('capture demo screenshots from the running web application',async({page})=>{
 await page.setViewportSize({width:1280,height:800});await page.goto('/');await page.locator('.sidebar').getByRole('button',{name:'路网拓扑与最短路径',exact:true}).click();await expect(page.getByLabel('文档标题')).toHaveValue('路网拓扑与最短路径');await expect(page.locator('.bn-editor')).toContainText('Dijkstra');await page.screenshot({path:'screenshots/main.png'})
 await page.keyboard.press('Control+k');await page.getByPlaceholder('搜索文档').fill('路网');await expect(page.getByRole('dialog').getByRole('button',{name:/路网拓扑/}).first()).toBeVisible();await page.screenshot({path:'screenshots/search.png'});await page.keyboard.press('Escape')
 await page.getByRole('button',{name:'知识关系图',exact:true}).click();await expect(page.getByTestId('graph-edge')).toHaveCount(3);await page.screenshot({path:'screenshots/graph.png'})
})
