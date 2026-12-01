# Nexus Demo

Nexus 是一个本地优先的个人知识工作空间 Demo。它提供分层文档、BlockNote 编辑、搜索、回收站、文档引用与图谱、公式、文献库及备份恢复。请先阅读 [DEMO_REPORT.md](DEMO_REPORT.md)：桌面版的部分交互和异常场景仍需人工验收，本项目不应被视为已验证的生产级存储。

## 环境和启动

已测试：Windows 11 家庭中文版 10.0.22631、Node.js 24.11.0、npm 11.6.1、Rust/Cargo 1.100.1、Visual Studio 2022 C++ 工具和 WebView2 158.0.4370.45。其他平台尚未验证；当前原生保存对话框和单实例锁使用 Windows API。

```powershell
npm ci
npm run dev
```

浏览器打开 http://127.0.0.1:5173/；端口固定且被占用时会报错。桌面开发和 Windows MSI 构建：

```powershell
npm run tauri dev
npm run tauri build -- --bundles msi
```

若新装 Rust 的终端找不到 Cargo，重开终端或在当前 PowerShell 中运行：

```powershell
$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"
```

本次 MSI 和可执行文件的实际路径见 [实施报告](DEMO_REPORT.md)。构建缓存清理后，首次桌面构建会重新编译依赖并需要更多时间。安装包未签名；它是本机生成的测试产物。不要同时打开多个桌面实例，应用使用单实例锁防止同一会话重复写入。

## 使用与数据

- `/` 插入编辑块；`[[` 选择文档引用；Ctrl+K 搜索；右栏显示大纲和反向链接。关系图节点可点击，支持平移和缩放。
- 选中文字可在浮动工具栏使用加粗、斜体、下划线、删除线和颜色；工具栏的“代码标记”可切换行内代码。对带代码标记的选中文字使用这些格式时，选中部分会先转为普通文字，再应用所选格式；可撤销。
- 在空白普通段落输入完整的 `$$q = k \cdot v$$`，或粘贴包含完整单行、多行 `$$...$$` 的 Markdown 文本，会将独立的公式转换为可编辑的块级公式。公式必须独占段落；若仅粘贴一条公式到已有文字的段落，该文本会原样保留。无效、空或未闭合的公式保留为文本，代码块不转换。
- 输入或粘贴行内 `$q$`、`$k$` 等有效 LaTeX 会自动显示为公式；点击公式可再次编辑。代码块和行内代码中的内容不会自动转换。
- 输入 `/公式` 并选择公式后，点击“添加TeX公式”输入源码；输入时实时预览，按 Enter 或点击框外收起编辑框。之后点击公式可再次编辑，Shift+Enter 可在源码中换行。
- 默认主图标为浅雾蓝版；浏览器标签及桌面窗口按系统深浅色偏好选择对应图标。应用界面和 Windows 原生标题栏目前固定为浅色，完整深色主题尚未实现。
- 文档变更自动保存，切换或关闭前等待待写入正文；保存失败时显示重试。浏览器强制关闭、崩溃或系统异常时，未提交的防抖窗口可能丢失；浏览器离开提示不能保证异步写入完成。
- Web 模式保存在该浏览器及当前 origin 的 IndexedDB 中；清理站点数据会删除内容。桌面模式使用 Tauri 应用数据目录中的 SQLite；本机实际路径为 `%APPDATA%\app.nexus.local\nexus.sqlite3`，设置页面显示运行时实际路径。两者不会自动共享数据。
- 数据默认不加密。请自行管理设备访问并定期导出备份；Demo 不承诺生产级零数据丢失。
- 图片仅支持本地 PNG、JPEG、WebP、GIF，单张原文件最多 5 MiB，随正文以 data URL 保存。应用的资源策略阻止自动加载远程图片；图片较多会使数据库及备份增大。
- 设置中导出 Nexus JSON；Markdown 单文档导出可能丢失高级块格式。JSON 恢复是全量覆盖：先校验并确认、保存当前备份，再事务替换。文件上限 50 MiB。浏览器恢复需要支持 File System Access 保存对话框；无法确认备份写入成功时会拒绝覆盖。两种模式可通过 JSON 迁移，兼容性仍建议先以副本验证。
- 数据模型和功能范围见 [Nexus_Demo_Spec.md](Nexus_Demo_Spec.md)。标签、深色主题、目录拖拽、Markdown 导入等 P2 功能未实现。

## 检查

```powershell
npm run typecheck
npm run lint
npm run test
npx playwright install chromium
npm run test:e2e
npm run test:performance
npm run build
cargo test --manifest-path src-tauri/Cargo.toml
npx playwright test tests/screenshots.spec.ts
```

性能测试使用 Playwright 独立浏览器上下文和测试数据库，不会修改日常工作区。`screenshots/` 中是 Web 预览运行截图，不是桌面窗口截图。生产构建有大 JavaScript 分块警告。第三方依赖及许可原文见 [THIRD_PARTY_NOTICES.md](public/THIRD_PARTY_NOTICES.md)。

回收站按层级显示同次删除的父子文档，支持搜索、恢复和多选彻底删除；恢复文档时同时恢复其同批子文档；如果父文档仍在回收站，则恢复到顶层。彻底删除仍按删除批次操作。彻底删除不可撤销，并会删除同次移入回收站的子文档；如果其他保留文档仍有引用或文献仍关联待删除文档，需先移除引用或解除关联。不同批次移入回收站的子文档会保留，父文档彻底删除后其位置调整为顶层。

设置中可切换浅色/深色及简体中文/English，选择保存在本地。语言设置改变软件界面，不会翻译已有文档内容。

备份提醒默认关闭，可在设置中选择 7 天或 30 天；提醒仅在应用运行时显示。桌面版确认保存后记录最近备份时间，浏览器下载无法确认文件已落盘，因此不会记录为已确认备份。

文档树支持拖拽：放到目标行的上、下边缘可排在该文档之前或之后，放到中间则移为子文档；也可继续通过文档菜单移动。
