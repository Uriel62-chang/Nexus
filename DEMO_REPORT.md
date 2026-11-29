# Nexus Demo 实施报告（进行中）

## 实际环境与状态

Windows 构建 22631；Node 24.11.0、npm 11.6.1、Rust/Cargo 1.100.1；WebView2 158.0.4370.45、Visual Studio 2022 C++ 工具。Web 固定端口 5173。Tauri 开发进程启动并创建了 SQLite 数据库，但尚未完成桌面窗口交互验证。

## 功能状态

F01–F06 部分实现：Web 已支持文档树、BlockNote 编辑、IndexedDB 持久化、基本搜索、收藏、软删除恢复、Markdown/JSON 导出；仍需按规格完成和验证全部细节。桌面 SQLite 接入和 Windows 保存对话框已编译，交互未验证。F11 部分实现：Web 测试覆盖校验、覆盖前导出和恢复；仍需完整 schema/桌面验证。F07–F10 未实现；P2 未完整实现。

## 当前检查

- `npm run typecheck`、`npm run lint`：通过。
- `npm run test`：5 项通过。
- `npm run test:e2e`：4 项通过，覆盖新建编辑切换重启、搜索导出与回收站、备份恢复及首次初始化。
- `cargo test --manifest-path src-tauri/Cargo.toml -j 2`：2 项通过，覆盖 SQLite 版本冲突和批次恢复。
- `npm run build`：通过，存在大包体积警告。
- `npm run tauri build`：失败，Rust 临时构建程序出现 Windows 拒绝访问或文件被占用；用户报告卡巴斯基弹窗，因果关系待确认。没有交付安装包。
- 桌面自动化辅助进程两次异常退出，不能据此判断原生窗口功能。

## 验收与风险

A01–A18 尚未完成完整逐项验收，不应以部分自动化结果替代人工检查。真实中文输入法、断网、大图、慢写入和异常退出、原生对话框及窗口关闭仍需验证。性能未测量。不要将本报告中的部分实现当作 P0/P1 全部完成。
