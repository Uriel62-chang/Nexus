# Nexus

Nexus 是正在开发的本地优先知识工作空间 Demo。当前版本尚未完成规格中的全部功能，不能作为可靠的生产数据存储使用。

## 环境与启动

已测试环境：Windows（构建 22631）、Node.js 24.11.0、npm 11.6.1、Rust/Cargo 1.100.1、Visual Studio 2022 C++ 工具和 WebView2。

```powershell
npm ci
npm run dev
```

浏览器打开 http://127.0.0.1:5173/ 。Web 数据位于当前浏览器、当前 origin 的 IndexedDB；清理站点数据会删除它。Tauri 使用独立的应用数据目录和 SQLite，不会自动共享 Web 数据。

```powershell
npm run typecheck
npm run lint
npm run test
npx playwright install chromium
npm run test:e2e
npm run build
cargo test --manifest-path src-tauri/Cargo.toml
npm run tauri dev
npm run tauri build
```

Rust 新安装后，可能需要重启终端，或将 `%USERPROFILE%\.cargo\bin` 加入当前终端 PATH。桌面功能和构建限制见 `DEMO_REPORT.md`。导入备份是覆盖操作；请保管导出的原始备份。Markdown 导出可能丢失高级块格式。
