# ConsoleKit

桌面端个人工作台：启动应用（应用域）· 管理技能资产（技能域）· 运行命令与监管进程（命令域）· 整理浏览器书签（书签域）。

- 设计简报与 80 张画板：`design/brief.md`（画布 <https://ardot.tencent.com/file/752167863684987>）
- 实现方案（插件式多域模块架构）：`docs/实现方案.md`
- 书签桥扩展（MV3，`chrome.bookmarks` 双向同步）：`extensions/bookmark-bridge/README.md`

## 开发

```bash
pnpm install          # 前端依赖
pnpm typecheck        # 全仓 TS 类型检查
npx eslint packages apps --ext .ts,.vue   # 隔离红线（R1–R3，含 SFC 的 <script setup>）

cargo check -p ck-kernel -p ck-mod-app -p ck-mod-skill -p ck-mod-command -p ck-mod-bookmark
cargo test -p ck-kernel    # 拔模块 / 迁移幂等 / R5 / R6 守门测试

cargo tauri dev       # 需 @tauri-apps/cli（apps/desktop devDeps）
```

## 结构

```
packages/kernel      前端内核：模块契约、EventBus、IPC、Esc 栈、平台分支
packages/ui          设计系统：tokens + PageHeader / FilterBar / ConfirmDialog / ToastStack
packages/mod-app     应用域（A 屏）
packages/mod-skill   技能域（S 屏）
packages/mod-command 命令域（C/R 屏）
packages/mod-bookmark 书签域（B 屏）
apps/desktop         组合根：壳 + 窗口 chrome + hub 首页 + tauri 壳 crate
crates/ck-kernel     后端内核：模块 trait、SQLite 迁移命名空间、配置、事件
crates/ck-mod-*      各域后端（含 bookmark：本地桥 / 快照 / 操作队列 / 导出 / GitHub 备份）
extensions/          MV3 扩展（bookmark-bridge：chrome.bookmarks 双向同步）
```

**隔离规则**：模块之间禁止互相依赖（eslint/cargo 双侧强制）；跨域只走 kernel 的 EventBus；
IPC 命令强制 `domain__action` 前缀；数据表前缀 `app_ / skill_ / cmd_ / bm_`；
拔掉任一模块（`cargo build --no-default-features` 或注释一行 register）壳照常启动。

## 运行（便携版）

单文件分发，无安装器：

```
ConsoleKit.exe          # 放任意目录，双击即用
└─ data/                # 首次运行自动生成（索引 / 设置 / 备份 / 回收站都在这里）
```

整个文件夹拷到别处 = 完整迁移。构建：`npx @tauri-apps/cli build`，产物在 `target/release/consolekit.exe`。
