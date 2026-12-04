<div align="center">
  <img src="public/nexus-light.png" alt="Nexus 图标" width="88" />
  <h1>Nexus</h1>
  <p><strong>把文档、文献与想法，组织在同一个本地工作空间。</strong></p>
  <p>
    <img alt="版本 0.1.0" src="https://img.shields.io/badge/version-0.1.0-345d7b" />
    <img alt="支持平台 Windows" src="https://img.shields.io/badge/platform-Windows-547a96" />
    <img alt="MIT 许可证" src="https://img.shields.io/badge/license-MIT-6b8a9f" />
  </p>
  <p><a href="#功能">功能</a> · <a href="#快速上手">快速上手</a> · <a href="#从源码构建">源码构建</a> · <a href="#数据与备份">数据与备份</a></p>
</div>

![Nexus 的文档编辑界面：层级知识库、笔记、公式与反向链接](screenshots/demo-main.png)

Nexus 是一个面向个人学习与研究的本地知识工作空间，将文档组织、文献管理和知识关联放在同一个桌面应用中。你可以用它整理课程笔记、阅读文献、记录实验，或维护自己的知识库。

> **开发状态**：当前为 0.1.0，以源码形式提供，仅支持 Windows。部分真实桌面交互和异常场景尚未完成验收。数据默认不加密，请定期将备份保存到其他位置。

## 功能

### 结构化文档与块编辑

文档和目录可以相互嵌套、拖动排序。使用块编辑器记录标题、列表、任务、表格、代码、图片和数学公式；输入 `[[` 可以引用其他文档。编辑器提供大纲、反向链接、搜索和单篇文档历史，可对比两个历史版本的标题与正文文字。

### 知识关联与关系图

文档引用将笔记连接起来，反向链接帮助查看哪些文档引用了当前内容。关系图基于实际引用提供局部关系、全局概览和分支视图，支持搜索、缩放、拖动节点及双击打开文档。节点较多时会分页显示。

![基于文档引用生成的关系图](screenshots/demo-graph.png)

### 文献管理

在文献库记录标题、作者、年份和类型，用阅读状态、搜索与筛选整理条目，并将文献关联到阅读笔记或本地 PDF。当前不提供内置 PDF 阅读器、DOI 自动检索或引文格式生成。

![文献库中的示例文献、阅读状态和关联笔记](screenshots/demo-literature.png)

### 工作台与检索

从工作台继续最近编辑的文档；通过侧栏搜索或 `Ctrl+K` 查找文档，按标题、正文或位置缩小范围。

<details>
<summary>查看工作台、搜索与深色模式</summary>
<br />

![工作台中的最近编辑文档](screenshots/demo-workspace.png)

![按内容搜索知识库文档](screenshots/search.png)

![深色模式下的文档编辑界面](screenshots/demo-dark.png)

</details>

### 本地数据与内容导出

工作区保存在本地 SQLite 数据库中，可创建快照并从备份或本地恢复记录恢复。文档和目录支持 Markdown 导出，目录导出保留子节点层级。

![从知识库选择 Markdown 导出](screenshots/export.png)

以上截图来自 UI 测试壳的实际界面，使用独立演示数据；文献列表中的部分条目为演示资料。截图不代表真实桌面文件对话框已完成验收。

## 学习与研究工作流

1. 在文献库登记阅读资料，创建并关联阅读笔记。
2. 用目录和文档组织课程知识、研究问题或实验记录。
3. 在笔记中引用相关文档，通过反向链接、关系图和搜索回顾联系。
4. 按需要创建工作区快照，或导出 Markdown 内容。

## 快速上手

目前没有提供可核实的安装包下载地址，请先[从源码构建](#从源码构建)。在新用户的数据目录中首次运行时，应用会创建本地工作区并提供示例内容。

1. 在知识库点击 **新建**，选择文档或目录。
2. 在文档中输入内容，输入 `[[` 搜索并引用另一篇文档。
3. 使用侧栏搜索、右侧大纲或关系图浏览内容。
4. 在 **设置 → 备份与恢复** 中创建工作区快照。

## 从源码构建

需要 Windows、Node.js 24 LTS 和 npm、Rust stable 与 Windows MSVC 工具链，以及 Microsoft Edge WebView2 Runtime。Visual Studio C++ Build Tools 需安装“使用 C++ 的桌面开发”工作负载；详见 [Tauri 前置要求](https://v2.tauri.app/start/prerequisites/)。首次安装依赖可能需要访问 npm、crates.io 和 Rust 工具链下载源。

在项目根目录的 PowerShell 中运行：

```powershell
npm ci
npm run tauri -- build --no-bundle
```

构建完成后，程序位于 `src-tauri/target/release/nexus.exe`；首次编译 Rust 依赖可能耗时较长。此命令不生成安装包。

普通 debug 构建被设计为拒绝启动，避免误用正式工作区。Vite 开发服务器用于浏览器 UI 测试，不是正式工作区：

```powershell
npm run dev
```

真实桌面开发测试应使用隔离构建，并指定独立、非正式数据目录：

```powershell
npm run tauri:test:build
$testRoot = Join-Path (Get-Location) "src-tauri/target/test-isolation-runs/my-run"
npm run tauri:test:prepare -- -Root $testRoot
npm run tauri:test:run -- -Root $testRoot
```

脚本需要可用的 PowerShell 和 Windows 桌面环境；不应使用正式数据库作为测试数据。

## 数据与备份

默认数据库位置为 `%APPDATA%/app.nexus.local/nexus.sqlite3`，实际位置可在设置中查看或迁移。图片以内嵌形式保存，可能增加数据库和快照大小。

“立即备份”创建带 SHA-256 完整性校验的 `.nexus` 快照，包含工作区内容和文档历史。校验用于发现内容变化，不证明文件来源，也不提供加密。建议将重要备份另存到不同磁盘并定期验证；断电或强制关闭仍可能丢失尚未写入的更改。

文献关联 PDF 只保存本机路径，PDF 原文件不会被复制或包含在工作区快照中；移动文件或迁移到其他电脑后可能需要重新关联。Markdown 适合阅读和迁移内容，但可能损失部分格式，也不包含文献关联或历史版本，不能代替工作区快照。[了解数据、备份与恢复的细节](docs/DATA_AND_BACKUP.md)。

## 技术栈

| 领域 | 实现 |
| --- | --- |
| 桌面与原生端 | Tauri 2、Rust、Windows API |
| 前端 | React、TypeScript、Vite；React 状态与 Context |
| 编辑器 | BlockNote、ProseMirror、KaTeX |
| 关系图 | SVG、Web Worker 布局计算 |
| 本地存储 | SQLite（rusqlite） |
| 测试 | Vitest、Playwright、Rust 单元测试 |

## 当前状态与限制

- 仅支持 Windows；macOS、Linux 尚未适配。当前以源码形式提供，未提供可核实的发布下载链接。
- 工作区数据默认不加密；自动化测试不能代替原生文件选择器、输入法和恢复流程的真实桌面验收。
- 关系图会按页面限制可见节点数量；大规模工作区的体验仍需进一步验证。
- 不提供 PDF / Word 导出、内置 PDF 阅读器、DOI 自动检索和引文格式生成。

## 开发与测试

```powershell
npm run typecheck
npm run lint
npm test
npx playwright install chromium
npm run test:ui-shell
cargo test --locked --manifest-path src-tauri/Cargo.toml
cargo test --locked --manifest-path src-tauri/Cargo.toml --features test-isolation
npm run build
```

UI 测试壳使用可丢弃的模拟数据，不连接正式数据库。`tests/legacy` 中保留的旧浏览器测试不属于当前测试集。提交问题或代码时，请移除个人文档、数据库、备份和其他敏感信息。

## 许可证

项目代码采用 [MIT License](LICENSE)；第三方依赖的许可见[第三方许可说明](public/THIRD_PARTY_NOTICES.md)。
