// Capture the real UI in the disposable ui-shell mode. Start with:
// npx vite --mode ui-shell --port 5176 --strictPort
const { chromium } = require('@playwright/test');
const fs = require('node:fs/promises');
const path = require('node:path');
const crypto = require('node:crypto');
const BASE = 'http://127.0.0.1:5176';
(async () => {
 const browser = await chromium.launch({headless:true});
 const page = await browser.newPage({viewport:{width:1280,height:800},deviceScaleFactor:1});
 try {
  await page.goto(BASE); await page.getByRole('button',{name:'工作台',exact:true}).waitFor();
  const result = await page.evaluate(async () => {
   if (!window.nexusUiShell) throw Error('Not an isolated UI test shell');
   const load = new Function('p','return import(p)');
   const repo = await load('/src/data/testRepository.ts'); const model = await load('/src/data/documentModel.ts');
   repo.resetUiShell(); const docs=await repo.listDocuments();
   const get=name=>docs.find(d=>d.title===name);
   const traffic=get('智慧交通'),road=get('路网拓扑与最短路径'),flow=get('交通流理论');
   await repo.updateDocument(road.id,{title:'交通状态预测'},road.title,1);
   await repo.updateDocument(flow.id,{title:'多源交通感知'},flow.title,1);
   const names=['实时路径规划','动态信号控制','车路协同','数据质量与评估','预测实验方案'];const ids={};
   for(const [i,name] of names.entries()){const parent=name==='预测实验方案'?road.id:traffic.id;const d=model.makeDoc(name,parent);d.id='20000000-0000-4000-8000-'+String(i+1).padStart(12,'0');d.order=100+i;ids[name]=d.id;await repo.addDocument(d,1)}
   const topics={
    '实时路径规划':{text:'融合实时路况与预计行程时间，为出行者动态选择可行路径。',links:[road.id,flow.id]},
    '动态信号控制':{text:'利用路口排队长度与到达流量调整信号配时，并评估延误变化。',links:[flow.id,road.id]},
    '车路协同':{text:'通过车辆、路侧设备与平台交换信息，辅助路口预警和交通管理。',links:[flow.id,ids['动态信号控制']]},
    '数据质量与评估':{text:'检查传感器缺失、异常值和时间同步，并记录误差及适用范围。',links:[flow.id,road.id]},
    '预测实验方案':{text:'按时间划分训练集与测试集，对比历史平均基线与预测模型。',links:[road.id,ids['数据质量与评估']]}
   };
   const labels=new Map([[road.id,'交通状态预测'],[flow.id,'多源交通感知'],...Object.entries(ids).map(([name,id])=>[id,name])]);
   for(const name of names){
    const item=await repo.getDocument(ids[name]),topic=topics[name];
    const refs=[{type:'text',text:'相关笔记：',styles:{}},...topic.links.flatMap((id,i)=>[{type:'docRef',props:{targetId:id,label:labels.get(id)}},...(i+1<topic.links.length?[{type:'text',text:' · ',styles:{}}]:[])])];
    const body=[{type:'paragraph',content:topic.text},{type:'paragraph',content:refs}];
    if(name==='预测实验方案')body.push({type:'image',props:{url:'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAIAAAACCAIAAAD91JpzAAAAEklEQVR4nGN0SKpmYGBgYgADAA1LASE55SuLAAAAAElFTkSuQmCC',name:'演示图片.png'}});
    await repo.save(item.id,item.revision,body,model.plainText(body),1);
   }
   const sensing=await repo.getDocument(flow.id);
   const sensingBody=[{type:'heading',props:{level:2},content:'数据来源'},{type:'paragraph',content:'融合路侧检测器、浮动车和道路事件信息，形成可用于预测的交通状态。'},{type:'paragraph',content:[{type:'text',text:'关联：',styles:{}},{type:'docRef',props:{targetId:road.id,label:'交通状态预测'}}]}];
   await repo.save(flow.id,sensing.revision,sensingBody,model.plainText(sensingBody),1);
   const full=await repo.getDocument(road.id);
   const body=[{type:'heading',props:{level:2},content:'问题与数据'},{type:'paragraph',content:'利用路侧检测器和浮动车数据，预测未来路段速度，为信号控制与路径规划提供参考。'},{type:'formula',props:{latex:'\\mathrm{MAE}=\\frac{1}{n}\\sum_{i=1}^{n}|y_i-\\hat{y}_i|'}},{type:'heading',props:{level:2},content:'建立基线'},{type:'paragraph',content:'以同一时间段的历史平均速度作为基线，再与预测模型的误差比较。'},{type:'codeBlock',props:{language:'python',name:'历史平均基线'},content:'def predict_speed(history):\n    return sum(history) / len(history)'},{type:'paragraph',content:[{type:'text',text:'相关笔记：',styles:{}},{type:'docRef',props:{targetId:flow.id,label:'多源交通感知'}},{type:'text',text:'、',styles:{}},{type:'docRef',props:{targetId:ids['预测实验方案'],label:'预测实验方案'}},{type:'text',text:'与',styles:{}},{type:'docRef',props:{targetId:ids['动态信号控制'],label:'动态信号控制'}}]}];
   await repo.save(full.id,full.revision,body,model.plainText(body),1);
   for(const item of await repo.listLiterature())await repo.deleteLiterature(item.id,1);
   const books=[['Diffusion Convolutional Recurrent Neural Network: Data-Driven Traffic Forecasting','Y. Li et al.',2018,'阅读中','论文',road.id],['Spatio-Temporal Graph Convolutional Networks: A Deep Learning Framework for Traffic Forecasting','B. Yu et al.',2018,'未读','论文',ids['预测实验方案']],['PressLight: Learning Max Pressure Control to Coordinate Traffic Signals in Arterial Network','H. Wei et al.',2019,'未读','论文',ids['动态信号控制']],['A Note on Two Problems in Connexion with Graphs','E. W. Dijkstra',1959,'已完成','论文',ids['实时路径规划']]];
   for(const [title,authors,year,status,kind,noteId] of books){const t=new Date().toISOString();await repo.upsertLiterature({id:crypto.randomUUID(),title,authors,year,status,kind,noteId,createdAt:t,updatedAt:t},1)}
   const exporter=await load('/src/data/exportTree.ts');const result=await exporter.buildTreeExport(traffic.id,await repo.listDocuments(),id=>repo.getDocument(id));return result;
  });
  // The browser adapter has no native folder writer. Persist the real export-plan
  // output in a fresh temporary directory for inspection; this is not a desktop export.
  const dir=path.join(process.cwd(),'src-tauri','target','readme-export-'+crypto.randomUUID());await fs.mkdir(dir,{recursive:false});
  for(const entry of result.entries){const file=path.join(dir,...entry.path);if(entry.content===undefined){await fs.mkdir(file,{recursive:true});continue}await fs.mkdir(path.dirname(file),{recursive:true});await fs.writeFile(file,entry.base64?Buffer.from(entry.content,'base64'):entry.content,{flag:'wx'})}
  console.log('Export plan output:',dir);console.log('Entries:',result.entries.map(e=>e.path.join('/')).join(' | '));console.log('External references:',result.missing.length);
  await page.reload();await page.getByRole('button',{name:'工作台',exact:true}).waitFor();await page.screenshot({path:'screenshots/demo-workspace.png',animations:'disabled'});
  await page.getByRole('button',{name:'交通状态预测',exact:true}).click();await page.getByText('问题与数据',{exact:true}).first().waitFor();await page.waitForTimeout(1500);await page.screenshot({path:'screenshots/demo-main.png',animations:'disabled'});
  await page.getByRole('button',{name:'知识库操作'}).click();await page.getByRole('menu',{name:'知识库操作'}).getByRole('menuitem',{name:'多选'}).click();await page.getByRole('checkbox',{name:'选择 智慧交通'}).check();await page.getByRole('toolbar',{name:'已选项目'}).waitFor();await page.screenshot({path:'screenshots/demo-multiselect.png',animations:'disabled'});await page.getByRole('button',{name:'退出多选模式'}).click();
  await page.keyboard.press('Control+k');await page.getByPlaceholder('搜索文档').fill('交通');await page.getByRole('dialog',{name:'搜索文档'}).getByRole('button').first().waitFor();await page.screenshot({path:'screenshots/search.png',animations:'disabled'});await page.keyboard.press('Escape');
  const row=page.locator('.tree-row').filter({has:page.getByRole('button',{name:'智慧交通',exact:true})});await row.click({button:'right'});await page.getByRole('menuitem',{name:'导出',exact:true}).click();await page.getByRole('menuitem',{name:'Markdown',exact:true}).waitFor();await page.screenshot({path:'screenshots/export.png',animations:'disabled'});await page.keyboard.press('Escape');
  await page.getByRole('button',{name:'关系图',exact:true}).click();await page.getByRole('button',{name:'全局概览'}).click();await page.getByLabel('范围').selectOption('documents');await page.getByRole('button',{name:'筛选',exact:true}).click();await page.getByLabel('显示孤立节点').uncheck();await page.getByRole('button',{name:'筛选',exact:true}).click();await page.locator('[data-testid="graph-edge"]').first().waitFor();await page.waitForTimeout(1200);await page.getByRole('button',{name:'放大',exact:true}).click();await page.getByRole('button',{name:'放大',exact:true}).click();await page.getByRole('button',{name:'放大',exact:true}).click();await page.waitForTimeout(400);await page.screenshot({path:'screenshots/demo-graph.png',animations:'disabled'});
  await page.getByRole('button',{name:'文献库',exact:true}).click();await page.getByText('A Note on Two Problems in Connexion with Graphs').waitFor();await page.screenshot({path:'screenshots/demo-literature.png',animations:'disabled'});
  await page.getByRole('button',{name:'更多',exact:true}).click();await page.getByRole('menuitem',{name:'设置',exact:true}).click();await page.getByLabel('当前主题').selectOption('dark');await page.getByRole('button',{name:'交通状态预测',exact:true}).click();await page.getByText('问题与数据',{exact:true}).first().waitFor();await page.waitForTimeout(1500);await page.screenshot({path:'screenshots/demo-dark.png',animations:'disabled'});
  await page.goto(BASE+'/tests/ui-recovery.html');await page.getByRole('dialog',{name:'恢复数据'}).screenshot({path:'screenshots/demo-recovery.png',animations:'disabled'});
 } finally { await browser.close() }
})().catch(e=>{console.error(e);process.exitCode=1});
