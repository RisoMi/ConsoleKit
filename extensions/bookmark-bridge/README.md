# ConsoleKit 书签桥（MV3 扩展）

让 ConsoleKit 通过浏览器自己的 `chrome.bookmarks` 接口读写书签，实现**真双向同步**。

## 为什么必须用扩展

Chromium 现在默认开启书签加密存储（`kEncryptBookmarks`，阶段 `write_both_read_prefer_encrypted`）：

- 书签同时写明文 `Bookmarks` 和加密副本，**加载时优先读加密副本**；
- 浏览器运行期间按内存状态整文件回写；
- 开了账号同步时，改动/删除会被云端版本覆盖。

所以外部程序直接改 `Bookmarks` 文件会被静默丢弃。只有扩展调 `chrome.bookmarks` API，浏览器才会把改动当成"本地修改"正常保存并同步。

## 支持哪些浏览器

| 浏览器 | 支持 | 说明 |
|---|---|---|
| Chrome | ✅ | 加载同目录即可 |
| Edge | ✅ | 微软文档确认 MV3 `bookmarks` API 受支持，`edge://extensions` 加载同一份 |
| Brave / Vivaldi / Opera | ✅ | 同属 Chromium，`chrome.*` 命名空间一致 |
| Firefox | ❌ | 用 `browser.bookmarks`，`BookmarkTreeNode.type` 等语义不同，需单独适配 |
| Safari | ❌ | 不提供 bookmarks 扩展 API |

**一次只连一个浏览器**：ConsoleKit 的桥是单实例单快照，两个扩展同时连会互相覆盖快照、抢操作队列。
第一个连上的浏览器会被绑定，其他浏览器会收到 `409`；要换浏览器先在 ConsoleKit 状态条点「断开」。

## 安装

1. 打开 `chrome://extensions`（Edge 是 `edge://extensions`），打开右上角「开发者模式」；
2. 点「加载已解压的扩展程序」，选本目录（`extensions/bookmark-bridge`）；
3. 在 ConsoleKit 的「书签」页顶部状态条复制 **端口** 与 **配对码**；
4. 点浏览器工具栏的扩展图标，粘贴端口与配对码，点「连接并同步」。

连接成功后状态条会变绿，并显示快照时间。

## 同步机制

| 方向 | 触发 | 说明 |
|---|---|---|
| 浏览器 → ConsoleKit | 每 1 分钟（`chrome.alarms`）+ 弹窗点「立即同步」 | 全树快照 `POST /snapshot` |
| ConsoleKit → 浏览器 | 操作入队（新建/改名/删除/移动） | 扩展拉 `GET /ops` 执行后逐个 `POST /ack`，执行完立刻回推快照 |

本地桥只监听 `127.0.0.1`，每个请求要带 `X-CK-Token` 配对码；配对码可在 ConsoleKit 里一键更换。

## 限制

- 扩展只在浏览器启动后工作，浏览器关闭时 ConsoleKit 只能看最后一次快照；
- 操作延迟最多 1 分钟（想立刻生效：点扩展图标 →「立即同步」）；
- 不处理移动设备书签的特殊标记，只搬运标题/网址/层级。
