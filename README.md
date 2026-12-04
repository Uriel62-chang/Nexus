<div align="center">
  <img src="public/nexus-light.png" alt="Nexus 图标" width="88" />
  <h1>Nexus</h1>
  <p><strong>把文档、文献与想法，组织在同一个本地工作空间。</strong></p>
  <p>Windows 桌面应用 · 本地存储 · 开发中</p>
  <p>
    <a href="#功能">功能</a> ·
    <a href="#从源码构建">从源码构建</a> ·
    <a href="#数据与备份">数据与备份</a> ·
    <a href="#参与开发">参与开发</a>
  </p>
</div>

![Nexus 文档编辑界面](screenshots/main.png)

Nexus 是一个面向个人学习与研究的知识工作空间。用文档记录内容，用目录整理资料，通过引用和关系图连接想法，再把文献与笔记放在一起管理。

> 当前版本为 **0.1.0**，以源码形式提供。仅支持 Windows；部分真实桌面交互和异常场景尚未完成验收。请定期将备份保存到其他位置。

## 功能

**书写与组织**

- 文档与目录可以互相嵌套、拖动排序，通过搜索、大纲和反向链接浏览内容。
- 块编辑器支持标题、列表、表格、代码块、数学公式、图片和文档引用。
- 支持单篇文档历史版本、回收站恢复，以及简体中文 / English、浅色 / 深色界面。

**连接与研究**

- 关系图基于文档中的实际引用，支持查看局部关联与全局概览。
- 文献库支持阅读状态、筛选、年份排序和关联笔记。

**保存与导出**

- 工作区使用本地 SQLite 数据库，支持快照备份、恢复和数据救援。
- 文档和目录支持 Markdown 导出，可保留下级内容的组织层级。

<details>
<summary>查看关系图与搜索界面</summary>
<br />

![关系图](screenshots/graph.png)

![搜索](screenshots/search.png)

</details>

截图使用模拟数据。

## 从源码构建

### 环境要求

- Windows、[Node.js 24 LTS](https://nodejs.org/) 和 npm。
- [Rust stable](https://www.rust-lang.org/tools/install) 与 Windows MSVC 工具链；Visual Studio C++ Build Tools 需要安装“使用 C++ 的桌面开发”工作负载。
- Microsoft Edge WebView2 Runtime。Windows 11 通常已安装；详见 [Tauri 前置要求](https://v2.tauri.app/start/prerequisites/)。

首次安装和构建可能需要访问 npm、crates.io 与 Rust 工具链下载源。macOS 和 Linux 尚未适配。

### 构建桌面程序

在项目根目录的 PowerShell 中运行：

```powershell
npm ci
npm run tauri -- build --no-bundle
```

构建完成后，程序位于：

```text
src-tauri/target/release/nexus.exe
```

首次构建需要编译 Rust 依赖，可能耗时较长。上述命令不生成安装包。正式程序使用当前 Windows 用户的数据目录；普通 debug 构建会拒绝启动，以避免开发时误用正式工作区。

## 数据与备份

默认数据库位于 `%APPDATA%/app.nexus.local/nexus.sqlite3`，实际路径可在设置中查看，也可以迁移到其他目录。数据默认不加密；图片以内嵌形式存储，会增加数据库和备份体积。

在 **设置 → 备份与恢复** 中，可以创建 `.nexus` 工作区快照。快照包含文档历史并带有 SHA-256 完整性校验；恢复前会检查并复制数据。建议将重要备份保存在不同磁盘，并定期验证。文档虽会自动保存，断电或强制关闭仍可能丢失尚未写入的更改。

单篇文档历史与工作区快照是两个独立功能。恢复历史版本前，应用会尝试保存当前版本；如果保存失败，恢复仍会继续并显示警告。“数据救援”中的不含历史备份和未经校验的原始数据导出有不同用途，请按界面提示操作。

恢复产物的自动清理只处理受当前 Windows 用户保护的清单中登记、且身份与内容未改变的文件；未登记的旧文件和原始救援目录会保留。该清单不构成对同一账户下恶意程序的安全边界。

## 导出 Markdown

在知识库中右键文档或目录，选择 **导出 → Markdown**。单篇文档导出为 `.md` 文件；目录或带下级内容的文档导出为保留层级的文件夹。有子节点的文档会生成同级的 Markdown 文件和同名文件夹。

目录导出会将内嵌图片放入 `assets`，并将范围内的文档引用转换为相对链接；范围外的引用保留文字并给出提示。同名目标目录不会被覆盖，非法或重复名称可能会调整。

Markdown 导出可能无法保留全部编辑器格式，也不包含文档历史和文献关联等完整工作区数据，不能代替工作区快照。目前不提供 PDF 或 Word 导出。

## 参与开发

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

Vite 浏览器模式和 UI 测试壳使用可丢弃的模拟数据，不是正式数据工作区。真实桌面交互测试可用 `npm run tauri:test:build` 构建隔离程序，并使用 `npm run tauri:test:prepare -- -Root <测试目录>` 和 `npm run tauri:test:run -- -Root <测试目录>` 准备、启动隔离环境；不要使用正式数据库作为测试数据。`tests/legacy` 是已停用的旧浏览器测试；自动化测试不能代替真实 Windows 文件选择器、输入法和恢复流程的操作验收。

提交修改前，请移除个人文档、数据库、备份和敏感信息。

## 许可证

项目代码采用 [MIT License](LICENSE)；第三方依赖的许可见[第三方许可说明](public/THIRD_PARTY_NOTICES.md)。
