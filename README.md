<div align="center">
  <img src="src-tauri/icons/nexus-light/icon.png" alt="Nexus 图标" width="88" />
  <h1>Nexus</h1>
  <p><strong>把文档、文献与想法，组织在同一个本地工作空间。</strong></p>
  <p>
    <img alt="版本 0.1.0" src="https://img.shields.io/badge/version-0.1.0-345d7b" />
    <img alt="支持平台 Windows" src="https://img.shields.io/badge/platform-Windows-547a96" />
    <img alt="MIT 许可证" src="https://img.shields.io/badge/license-MIT-6b8a9f" />
  </p>
</div>

**Nexus 面向本地个人使用，文档、文献记录和编辑历史都保存在自己的电脑上。** 你可以用目录整理学习与研究资料，用块编辑器记笔记，通过引用连接相关文档，并将文献与阅读笔记关联起来。

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="screenshots/demo-dark.png">
    <source media="(prefers-color-scheme: light)" srcset="screenshots/demo-main.png">
    <img alt="Nexus 知识工作空间：文档树、笔记、公式与文档引用" src="screenshots/demo-main.png">
  </picture>
</p>

*文档编辑：以课程笔记组织公式、伪代码和相关引用。*

> **开发状态**　Nexus 处于早期开发阶段（v0.1.0），目前支持 Windows，通过源码构建使用。部分桌面交互和异常场景仍在验证中。

<p align="center"><a href="#功能">功能</a> · <a href="#快速上手">快速上手</a> · <a href="#从源码构建">源码构建</a> · <a href="#数据与备份">数据与备份</a></p>

## 功能

### 结构化文档与块编辑

文档和目录可以相互嵌套、拖动排序。使用块编辑器记录标题、列表、任务、表格、代码、图片和数学公式；输入 `[[` 可以引用其他文档。编辑器提供大纲、引用与被引用列表、搜索和单篇文档历史，可对比两个历史版本的标题与正文文字。

在知识库菜单中选择“多选”，可以勾选文档和目录，批量移动或移入回收站。选中父项会包含全部下级；“全选”覆盖所有未删除节点，包括折叠的内容。删除前会显示实际涉及的范围。

<details>
<summary>查看知识库多选界面</summary>
<br />

![知识库中勾选目录及下级项目](screenshots/demo-multiselect.png)

</details>

### 知识关联与关系图

文档引用将笔记连接起来，右侧的“引用”和“被引用”分别展示当前文档引用的内容与引用当前文档的笔记。关系图基于实际引用提供局部关系、全局概览和分支视图，支持搜索、缩放、拖动节点及双击打开文档。节点较多时会分页显示。

![基于文档引用生成的关系图](screenshots/demo-graph.png)

*关系图：在全局文档网络中查看引用关系。*

### 文献管理

在文献库记录标题、作者、年份和类型，用阅读状态、搜索与筛选整理条目，并将文献关联到阅读笔记或本地 PDF。当前不提供内置 PDF 阅读器、DOI 自动检索或引文格式生成。

![文献库中的示例文献、阅读状态和关联笔记](screenshots/demo-literature.png)

*文献库：记录阅读状态，并关联知识库中的笔记。*

### 工作台与检索

从工作台继续最近编辑的文档；通过侧栏搜索或 `Ctrl+K` 查找文档，按标题、正文或位置缩小范围。

<details>
<summary>查看工作台与搜索界面</summary>
<br />

![工作台中的最近编辑文档](screenshots/demo-workspace.png)

![按内容搜索知识库文档](screenshots/search.png)

</details>

### 本地数据与内容导出

工作区保存在本地 SQLite 数据库中，可创建快照，并通过备份文件或本地恢复记录还原工作区。文档和目录支持 Markdown 导出，目录导出保留子节点层级。

![选择备份文件或本地记录的恢复入口](screenshots/demo-recovery.png)

*恢复入口：选择备份文件或本地恢复记录后再检查。*

导出含子文档的“交通工程”文档时，目录结构如下（节选自 UI 测试环境的转换结果）：

```text
交通工程/
├── 交通工程.md
├── 交通工程/
│   ├── 路网拓扑与最短路径.md
│   ├── 最短路径算法.md
│   ├── 最短路径算法/
│   │   ├── Dijkstra 算法.md
│   │   └── A_ 算法.md
│   └── 实验方案.md
└── assets/
    └── 附件-1.png
```

`A* 算法`中的 `*` 会为兼容文件系统而替换为 `_`。文档引用转换为指向导出文件的相对链接；目录树省略了其他导出文件。上例由测试环境执行实际内容转换后写入临时目录核对，未验证原生文件选择器。

<details>
<summary>查看 Markdown 导出菜单</summary>
<br />

![从知识库选择 Markdown 导出](screenshots/export.png)

</details>

截图来自 UI 测试环境，使用独立演示数据；恢复入口使用组件测试环境，不代表桌面备份恢复流程已完成验收。

## 学习与研究工作流

1. 在文献库登记阅读资料，创建并关联阅读笔记。
2. 用目录和文档组织课程知识、研究问题或实验记录。
3. 在笔记中引用相关文档，通过“引用”“被引用”、关系图和搜索回顾联系。

工作区快照和 Markdown 导出可以在任意阶段按需使用。

## 快速上手

当前通过源码构建使用，请先[构建桌面程序](#从源码构建)。首次启动时，应用会在本机创建工作区并提供示例内容。

1. 在知识库点击 **新建**，选择文档或目录。
2. 在文档中输入内容，输入 `[[` 搜索并引用另一篇文档。
3. 使用侧栏搜索、右侧大纲或关系图浏览内容。
4. 在 **设置 → 备份与恢复** 中创建工作区快照。

## 从源码构建

需要 Windows、Node.js 和 npm、Rust stable 与 Windows MSVC 工具链，以及 Microsoft Edge WebView2 Runtime。推荐 Node.js 24 LTS；项目声明支持 Node.js 22.12 及以上的 22.x、24.x，以及 26 及以上版本。Visual Studio C++ Build Tools 需安装“使用 C++ 的桌面开发”工作负载；详见 [Tauri 前置要求](https://v2.tauri.app/start/prerequisites/)。首次安装依赖可能需要访问 npm、crates.io 和 Rust 工具链下载源。

在项目根目录的 PowerShell 中运行：

```powershell
git clone https://github.com/Uriel62-chang/Nexus.git
cd Nexus
npm ci
npm run tauri -- build --no-bundle
.\src-tauri\target\release\nexus.exe
```

构建完成后，程序位于 `src-tauri/target/release/nexus.exe`；首次编译 Rust 依赖可能耗时较长。此命令不生成安装包。

普通 debug 构建被设计为拒绝启动，避免误用正式工作区。浏览器 UI 测试环境使用独立模拟数据，不是正式工作区：

```powershell
npm run dev -- --mode ui-shell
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

> **本地数据库和 `.nexus` 备份文件默认不加密。** 能读取这些文件的人也能读取其中的笔记。若担心设备遗失，可使用 BitLocker 保护存放文件的磁盘。为防硬盘故障，请在另一块物理磁盘上保留近期快照，并定期验证。

默认数据库位置为 `%APPDATA%/app.nexus.local/nexus.sqlite3`，实际位置可在设置中查看或迁移。图片以内嵌形式保存，可能增加数据库和快照大小。

“立即备份”创建包含工作区内容和文档历史的 `.nexus` 快照。SHA-256 校验用于发现文件内容变化，文件来源仍需自行确认。断电或强制关闭时，尚未写入数据库的更改可能丢失。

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

- macOS、Linux 尚未适配；当前仅提供源码。
- 原生文件选择器、输入法和恢复流程仍需进一步在真实桌面环境中验证。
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

UI 测试环境使用可丢弃的模拟数据，不连接正式数据库。`tests/legacy` 中保留的旧浏览器测试不属于当前测试集。提交问题或代码时，请移除个人文档、数据库、备份和其他敏感信息。

## 许可证

项目代码采用 [MIT License](LICENSE)；第三方依赖的许可见[第三方许可说明](public/THIRD_PARTY_NOTICES.md)。
