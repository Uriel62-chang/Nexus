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
   const traffic=get('智慧交通'),road=get('路网拓扑与最短路径'),flow=get('交通流理论'),reading=get('文献阅读笔记'),experiment=get('实验记录模板');
   const names=['最短路径算法','Dijkstra 算法','A* 算法','交通分配模型','用户均衡','系统最优','路径选择模型','实验方案','仿真结果','出行需求分析'];const ids={};
   for(const [i,name] of names.entries()){const parent=(name==='Dijkstra 算法'||name==='A* 算法')?ids['最短路径算法']:traffic.id;const d=model.makeDoc(name,parent);d.id=`20000000-0000-4000-8000-${String(i+1).padStart(12,'0')}`;d.order=100+i;ids[name]=d.id;await repo.addDocument(d,1)}
   const relations={'最短路径算法':['Dijkstra 算法','A* 算法'],'Dijkstra 算法':['最短路径算法','交通分配模型'],'A* 算法':['最短路径算法','路径选择模型'],'交通分配模型':['用户均衡','系统最优','路径选择模型'],'用户均衡':['路径选择模型','仿真结果'],'系统最优':['交通分配模型','仿真结果'],'路径选择模型':['出行需求分析','交通分配模型'],'实验方案':['仿真结果','Dijkstra 算法'],'仿真结果':['实验方案','用户均衡'],'出行需求分析':['交通分配模型','路径选择模型']};
   for(const name of names){const item=await repo.getDocument(ids[name]);const content=[{type:'text',text:'相关笔记：',styles:{}},...relations[name].flatMap((target,i)=>[{type:'docRef',props:{targetId:ids[target],label:target}},...(i+1<relations[name].length?[{type:'text',text:' · ',styles:{}}]:[])])];const body=[{type:'paragraph',content}];if(name==='实验方案')body.push({type:'image',props:{url:'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAIAAAACCAIAAAD91JpzAAAAEklEQVR4nGN0SKpmYGBgYgADAA1LASE55SuLAAAAAElFTkSuQmCC',name:'演示图片.png'}});await repo.save(item.id,item.revision,body,`相关笔记 ${name}`,1)}
   const full=await repo.getDocument(road.id);const body=[{type:'heading',props:{level:2},content:'问题与模型'},{type:'paragraph',content:'将道路交叉口视为节点、路段视为边，路径成本由各路段权重之和构成。最短路径问题是在可达路径中寻找总成本最小的一条。'},{type:'formula',props:{latex:'\\min_{p \\in P} \\sum_{e \\in p} w_e'}},{type:'heading',props:{level:2},content:'Dijkstra 算法'},{type:'paragraph',content:'当边权非负时，逐步确定起点到各节点的最短距离，并对相邻节点执行松弛。'},{type:'codeBlock',props:{language:'text',name:'Dijkstra 算法伪代码'},content:'初始化起点距离为 0，其余距离为无穷大\n反复取出未处理的最小距离节点\n用该节点更新相邻节点的最短距离'},{type:'paragraph',content:[{type:'text',text:'延伸阅读：',styles:{}},{type:'docRef',props:{targetId:ids['Dijkstra 算法'],label:'Dijkstra 算法'}},{type:'text',text:'、',styles:{}},{type:'docRef',props:{targetId:ids['A* 算法'],label:'A* 算法'}},{type:'text',text:'与',styles:{}},{type:'docRef',props:{targetId:flow.id,label:'交通流理论'}}]}];await repo.save(full.id,full.revision,body,'路网拓扑 最短路径 Dijkstra 算法',1);
   for(const item of await repo.listLiterature())await repo.deleteLiterature(item.id,1);
   const books=[['A Formal Basis for the Heuristic Determination of Minimum Cost Paths','P. E. Hart, N. J. Nilsson, B. Raphael',1968,'阅读中','论文',ids['A* 算法']],['A Note on Two Problems in Connexion with Graphs','E. W. Dijkstra',1959,'已完成','论文',road.id],['Some Theoretical Aspects of Road Traffic Research','J. G. Wardrop',1952,'阅读中','论文',ids['用户均衡']],['Urban Transportation Networks','Y. Sheffi',1985,'未读','教材',reading.id],['Studies in the Economics of Transportation','M. Beckmann, C. B. McGuire, C. B. Winsten',1956,'未读','教材',ids['交通分配模型']]];
   for(const [title,authors,year,status,kind,noteId] of books){const t=new Date().toISOString();await repo.upsertLiterature({id:crypto.randomUUID(),title,authors,year,status,kind,noteId,createdAt:t,updatedAt:t},1)}
   const exporter=await load('/src/data/exportTree.ts');const result=await exporter.buildTreeExport(traffic.id,await repo.listDocuments(),id=>repo.getDocument(id));return result;
  });
  // The browser adapter has no native folder writer. Persist the real export-plan
  // output in a fresh temporary directory for inspection; this is not a desktop export.
  const dir=path.join(process.cwd(),'src-tauri','target','readme-export-'+crypto.randomUUID());await fs.mkdir(dir,{recursive:false});
  for(const entry of result.entries){const file=path.join(dir,...entry.path);if(entry.content===undefined){await fs.mkdir(file,{recursive:true});continue}await fs.mkdir(path.dirname(file),{recursive:true});await fs.writeFile(file,entry.base64?Buffer.from(entry.content,'base64'):entry.content,{flag:'wx'})}
  console.log('Export plan output:',dir);console.log('Entries:',result.entries.map(e=>e.path.join('/')).join(' | '));console.log('External references:',result.missing.length);
  await page.reload();await page.getByRole('button',{name:'工作台',exact:true}).waitFor();await page.screenshot({path:'screenshots/demo-workspace.png',animations:'disabled'});
  await page.getByRole('button',{name:'路网拓扑与最短路径',exact:true}).click();await page.getByText('问题与模型',{exact:true}).first().waitFor();await page.screenshot({path:'screenshots/demo-main.png',animations:'disabled'});
  await page.getByRole('button',{name:'知识库操作'}).click();await page.getByRole('menu',{name:'知识库操作'}).getByRole('menuitem',{name:'多选'}).click();await page.getByRole('checkbox',{name:'选择 智慧交通'}).check();await page.getByRole('toolbar',{name:'已选项目'}).waitFor();await page.screenshot({path:'screenshots/demo-multiselect.png',animations:'disabled'});await page.getByRole('button',{name:'退出多选模式'}).click();
  await page.keyboard.press('Control+k');await page.getByPlaceholder('搜索文档').fill('交通');await page.getByRole('dialog',{name:'搜索文档'}).getByRole('button').first().waitFor();await page.screenshot({path:'screenshots/search.png',animations:'disabled'});await page.keyboard.press('Escape');
  const row=page.locator('.tree-row').filter({has:page.getByRole('button',{name:'智慧交通',exact:true})});await row.click({button:'right'});await page.getByRole('menuitem',{name:'导出',exact:true}).click();await page.getByRole('menuitem',{name:'Markdown',exact:true}).waitFor();await page.screenshot({path:'screenshots/export.png',animations:'disabled'});await page.keyboard.press('Escape');
  await page.getByRole('button',{name:'关系图',exact:true}).click();await page.getByRole('button',{name:'全局概览'}).click();await page.getByLabel('范围').selectOption('documents');await page.getByRole('button',{name:'筛选',exact:true}).click();await page.getByLabel('显示孤立节点').uncheck();await page.getByRole('button',{name:'筛选',exact:true}).click();await page.locator('[data-testid="graph-edge"]').first().waitFor();await page.waitForTimeout(1200);await page.getByRole('button',{name:'放大',exact:true}).click();await page.getByRole('button',{name:'放大',exact:true}).click();await page.getByRole('button',{name:'放大',exact:true}).click();await page.waitForTimeout(400);await page.screenshot({path:'screenshots/demo-graph.png',animations:'disabled'});
  await page.getByRole('button',{name:'文献库',exact:true}).click();await page.getByText('A Note on Two Problems in Connexion with Graphs').waitFor();await page.screenshot({path:'screenshots/demo-literature.png',animations:'disabled'});
  await page.getByRole('button',{name:'更多',exact:true}).click();await page.getByRole('menuitem',{name:'设置',exact:true}).click();await page.getByLabel('当前主题').selectOption('dark');await page.getByRole('button',{name:'路网拓扑与最短路径',exact:true}).click();await page.getByText('问题与模型',{exact:true}).first().waitFor();await page.screenshot({path:'screenshots/demo-dark.png',animations:'disabled'});
  await page.goto(BASE+'/tests/ui-recovery.html');await page.getByRole('dialog',{name:'恢复数据'}).screenshot({path:'screenshots/demo-recovery.png',animations:'disabled'});
 } finally { await browser.close() }
})().catch(e=>{console.error(e);process.exitCode=1});
