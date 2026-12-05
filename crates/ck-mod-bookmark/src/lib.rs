//! 书签域（M5）：浏览器书签的只读快照 + 操作队列 + 本地桥。
//!
//! 为什么不能直接改 `Bookmarks` 文件：Chromium 的 `kEncryptBookmarks` 默认开启
//! （stage = write_both_read_prefer_encrypted），书签同时写明文与加密两份、**加载时优先读加密**；
//! 加上浏览器运行中会按内存状态整文件回写、云同步冲突偏向云端，文件层面的写入会被静默丢弃。
//! 因此真正的双向同步必须由浏览器内扩展调 `chrome.bookmarks` API 完成。
//!
//! 本模块的职责：
//! - 在 `127.0.0.1:<port>` 起一个仅本机可访问的桥，扩展来推快照 / 取操作 / 回报结果；
//! - 快照与操作队列落 SQLite（R5：只建 `bm_` 前缀表）；
//! - 导出（Netscape HTML / JSON）与 GitHub 备份（Contents API）。
//!
//! 依赖红线（R1）：只依赖 `ck-kernel`。

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU16, Ordering};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use base64::Engine as _;
use ck_kernel::{CommandEntry, DomainId, DomainModule, DomainStats, EventBus, KernelDb, KernelError};
use tiny_http::{Header, Response, Server, StatusCode};

const MIGRATIONS: &[(i64, &str)] = &[(
    1,
    r#"
    CREATE TABLE IF NOT EXISTS bm_snapshot (
        id INTEGER PRIMARY KEY CHECK (id = 1),
        tree TEXT NOT NULL,
        at INTEGER NOT NULL
    );
    CREATE TABLE IF NOT EXISTS bm_ops (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        kind TEXT NOT NULL,
        payload TEXT NOT NULL,
        status TEXT NOT NULL DEFAULT 'pending',
        error TEXT,
        created_at INTEGER NOT NULL,
        done_at INTEGER
    );
    CREATE INDEX IF NOT EXISTS idx_bm_ops_status ON bm_ops(status);
    CREATE TABLE IF NOT EXISTS bm_settings (
        key TEXT PRIMARY KEY,
        value TEXT NOT NULL
    );
    CREATE TABLE IF NOT EXISTS bm_backup_log (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        at INTEGER NOT NULL,
        target TEXT NOT NULL,
        status TEXT NOT NULL,
        detail TEXT
    );
    "#,
)];

const DEFAULT_PORT: u16 = 47821;
/// 桥只接受这几种操作，扩展侧按 kind 分派
const OP_KINDS: [&str; 4] = ["create", "update", "remove", "move"];

fn now_millis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// 无 rand 依赖的随机串：RandomState 每次实例化换种子
fn random_token() -> String {
    use std::hash::{BuildHasher, Hasher};
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_i64(now_millis());
    h.write_u32(std::process::id());
    format!("{:016x}", h.finish())
}

fn str_arg(args: &serde_json::Value, key: &str) -> Result<String, KernelError> {
    args.get(key)
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .ok_or_else(|| KernelError::Module(format!("missing {key}")))
}

struct BookmarkHandle {
    db: Arc<KernelDb>,
    bus: Arc<EventBus>,
    #[allow(dead_code)]
    data_dir: Arc<Path>,
    port: Arc<AtomicU16>,
}

impl BookmarkHandle {
    // ---------------- 设置 ----------------
    fn setting_get(&self, key: &str) -> Option<String> {
        self.db
            .with_conn(|conn| {
                conn.query_row("SELECT value FROM bm_settings WHERE key=?1", [key], |r| {
                    r.get::<_, String>(0)
                })
                .map_err(|e| KernelError::Db(e.to_string()))
            })
            .ok()
    }

    fn setting_set(&self, key: &str, value: &str) -> Result<(), KernelError> {
        self.db.with_conn(|conn| {
            conn.execute(
                "INSERT INTO bm_settings (key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value=excluded.value",
                rusqlite::params![key, value],
            )
            .map_err(|e| KernelError::Db(e.to_string()))?;
            Ok(())
        })
    }

    /// 浏览器身份绑定：同一时间只允许一个浏览器连（两个扩展会互相覆盖快照、抢操作队列）
    fn bind_client(&self, id: &str, name: &str) -> bool {
        if id.is_empty() {
            return true;
        }
        match self.setting_get("boundClientId") {
            Some(bound) if !bound.is_empty() => bound == id,
            _ => {
                let _ = self.setting_set("boundClientId", id);
                let _ = self.setting_set("boundClientName", name);
                true
            }
        }
    }

    fn unbind_client(&self) -> Result<serde_json::Value, KernelError> {
        self.setting_set("boundClientId", "")?;
        self.setting_set("boundClientName", "")?;
        Ok(serde_json::json!({ "ok": true }))
    }

    /// 配对码：扩展在弹窗里粘贴它，之后每个请求带 `X-CK-Token`
    fn pair_token(&self) -> String {
        if let Some(t) = self.setting_get("pairToken") {
            if !t.is_empty() {
                return t;
            }
        }
        let t = random_token();
        let _ = self.setting_set("pairToken", &t);
        t
    }

    fn reset_pair_token(&self) -> String {
        let t = random_token();
        let _ = self.setting_set("pairToken", &t);
        t
    }

    // ---------------- 快照 ----------------
    fn snapshot_save(&self, tree: &serde_json::Value) -> Result<serde_json::Value, KernelError> {
        let text = tree.to_string();
        let at = now_millis();
        self.db.with_conn(|conn| {
            conn.execute(
                "INSERT INTO bm_snapshot (id, tree, at) VALUES (1, ?1, ?2)
                 ON CONFLICT(id) DO UPDATE SET tree=excluded.tree, at=excluded.at",
                rusqlite::params![text, at],
            )
            .map_err(|e| KernelError::Db(e.to_string()))?;
            Ok(())
        })?;
        self.setting_set("lastSeenAt", &at.to_string())?;
        Ok(serde_json::json!({ "at": at }))
    }

    fn snapshot_get(&self) -> Result<serde_json::Value, KernelError> {
        let row: Option<(String, i64)> = self
            .db
            .with_conn(|conn| {
                match conn.query_row("SELECT tree, at FROM bm_snapshot WHERE id=1", [], |r| {
                    Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
                }) {
                    Ok(v) => Ok(Some(v)),
                    Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
                    Err(e) => Err(KernelError::Db(e.to_string())),
                }
            })
            .unwrap_or(None);
        match row {
            Some((tree, at)) => {
                let parsed: serde_json::Value = serde_json::from_str(&tree).unwrap_or(serde_json::Value::Null);
                Ok(serde_json::json!({ "at": at, "tree": parsed }))
            }
            None => Ok(serde_json::json!({ "at": 0, "tree": serde_json::Value::Null })),
        }
    }

    // ---------------- 操作队列 ----------------
    fn op_enqueue(&self, kind: &str, payload: &serde_json::Value) -> Result<serde_json::Value, KernelError> {
        if !OP_KINDS.contains(&kind) {
            return Err(KernelError::Module(format!("未知操作：{kind}")));
        }
        let id = self.db.with_conn(|conn| {
            conn.execute(
                "INSERT INTO bm_ops (kind, payload, status, created_at) VALUES (?1, ?2, 'pending', ?3)",
                rusqlite::params![kind, payload.to_string(), now_millis()],
            )
            .map_err(|e| KernelError::Db(e.to_string()))?;
            Ok(conn.last_insert_rowid())
        })?;
        Ok(serde_json::json!({ "id": id, "kind": kind }))
    }

    fn op_list(&self, limit: u32) -> Result<serde_json::Value, KernelError> {
        let ops: Vec<serde_json::Value> = self
            .db
            .with_conn(|conn| {
                let mut stmt = conn
                    .prepare(
                        "SELECT id, kind, payload FROM bm_ops WHERE status='pending'
                         ORDER BY id ASC LIMIT ?1",
                    )
                    .map_err(|e| KernelError::Db(e.to_string()))?;
                let rows = stmt
                    .query_map([limit], |r| {
                        Ok((
                            r.get::<_, i64>(0)?,
                            r.get::<_, String>(1)?,
                            r.get::<_, String>(2)?,
                        ))
                    })
                    .map_err(|e| KernelError::Db(e.to_string()))?
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(|e| KernelError::Db(e.to_string()))?;
                Ok(rows
                    .into_iter()
                    .map(|(id, kind, payload)| {
                        serde_json::json!({
                            "id": id, "kind": kind,
                            "payload": serde_json::from_str::<serde_json::Value>(&payload)
                                .unwrap_or(serde_json::Value::Null),
                        })
                    })
                    .collect())
            })
            .unwrap_or_default();
        Ok(serde_json::json!({ "ops": ops }))
    }

    fn op_ack(&self, id: i64, ok: bool, error: Option<String>) -> Result<serde_json::Value, KernelError> {
        let status = if ok { "done" } else { "failed" };
        self.db.with_conn(|conn| {
            conn.execute(
                "UPDATE bm_ops SET status=?1, error=?2, done_at=?3 WHERE id=?4",
                rusqlite::params![status, error, now_millis(), id],
            )
            .map_err(|e| KernelError::Db(e.to_string()))?;
            Ok(())
        })?;
        Ok(serde_json::json!({ "id": id, "status": status }))
    }

    fn op_clear(&self) -> Result<serde_json::Value, KernelError> {
        let n = self.db.with_conn(|conn| {
            conn.execute("DELETE FROM bm_ops WHERE status<>'pending'", [])
                .map_err(|e| KernelError::Db(e.to_string()))
        })?;
        Ok(serde_json::json!({ "removed": n }))
    }

    // ---------------- 状态 ----------------
    fn status(&self) -> Result<serde_json::Value, KernelError> {
        let pending: i64 = self
            .db
            .with_conn(|conn| {
                conn.query_row("SELECT COUNT(*) FROM bm_ops WHERE status='pending'", [], |r| r.get(0))
                    .map_err(|e| KernelError::Db(e.to_string()))
            })
            .unwrap_or(0);
        let snap = self.snapshot_get()?;
        let last_seen = self
            .setting_get("lastSeenAt")
            .and_then(|v| v.parse::<i64>().ok())
            .unwrap_or(0);
        Ok(serde_json::json!({
            "port": self.port.load(Ordering::Relaxed),
            "pairToken": self.pair_token(),
            "snapshotAt": snap["at"],
            "hasSnapshot": !snap["tree"].is_null(),
            "pendingOps": pending,
            "lastSeenAt": last_seen,
            "connected": last_seen > 0 && now_millis() - last_seen < 120_000,
            "boundClientName": self.setting_get("boundClientName").unwrap_or_default(),
            "boundClientId": self.setting_get("boundClientId").unwrap_or_default(),
        }))
    }

    // ---------------- 导出 ----------------
    /// Netscape 书签文件（浏览器「导入书签」直接认这个格式）
    fn export_html(&self) -> Result<serde_json::Value, KernelError> {
        let snap = self.snapshot_get()?;
        let tree = &snap["tree"];
        if tree.is_null() {
            return Err(KernelError::Module("还没有书签快照，先连接扩展".into()));
        }
        let mut out = String::from(
            "<!DOCTYPE NETSCAPE-Bookmark-file-1>\n\
             <META HTTP-EQUIV=\"Content-Type\" CONTENT=\"text/html; charset=UTF-8\">\n\
             <TITLE>Bookmarks</TITLE>\n<H1>Bookmarks</H1>\n<DL><p>\n",
        );
        if let Some(roots) = tree.get("roots").and_then(|v| v.as_object()) {
            // Chrome 三个根；Firefox 还会多一个「书签菜单」(menu)。未知根按出现顺序补在后面。
            const KNOWN: [&str; 4] = ["bookmark_bar", "menu", "other", "synced"];
            for key in KNOWN {
                if let Some(node) = roots.get(key) {
                    write_html_node(&mut out, node, 1);
                }
            }
            for (key, node) in roots.iter() {
                if !KNOWN.contains(&key.as_str()) {
                    write_html_node(&mut out, node, 1);
                }
            }
        }
        out.push_str("</DL><p>\n");
        Ok(serde_json::json!({
            "content": out,
            "suggestedName": format!("bookmarks-{}.html", today_stamp()),
        }))
    }

    fn export_json(&self) -> Result<serde_json::Value, KernelError> {
        let snap = self.snapshot_get()?;
        if snap["tree"].is_null() {
            return Err(KernelError::Module("还没有书签快照，先连接扩展".into()));
        }
        Ok(serde_json::json!({
            "content": serde_json::to_string_pretty(&snap["tree"])
                .map_err(|e| KernelError::Module(e.to_string()))?,
            "suggestedName": format!("bookmarks-{}.json", today_stamp()),
        }))
    }

    // ---------------- 导入浏览器导出文件 ----------------
    /// 解析 Netscape HTML / JSON 书签文件，按 URL 去重后逐个塞进操作队列。
    /// 不做目录重建：全部导到 `parentId` 指定的文件夹（前端默认当前选中目录）。
    fn import_file(&self, args: &serde_json::Value) -> Result<serde_json::Value, KernelError> {
        let path = str_arg(args, "path")?;
        let parent_id = str_arg(args, "parentId")?;
        let raw = std::fs::read_to_string(&path)
            .map_err(|e| KernelError::Module(format!("读取文件失败：{e}")))?;

        let found = if raw.trim_start().starts_with('{') {
            parse_json_bookmarks(&raw)
        } else {
            parse_netscape_bookmarks(&raw)
        };
        if found.is_empty() {
            return Err(KernelError::Module("文件里没解析到书签".into()));
        }

        // 现有快照里的 URL 全部归一化，用于跳过重复
        let mut seen = std::collections::HashSet::new();
        let snap = self.snapshot_get()?;
        if let Some(roots) = snap["tree"].get("roots") {
            collect_snapshot_urls(roots, &mut seen);
        }

        let total = found.len();
        let mut added = 0usize;
        let mut skipped = 0usize;
        for (url, title) in found {
            let key = normalize_url(&url);
            if key.is_empty() || !seen.insert(key) {
                skipped += 1;
                continue;
            }
            self.op_enqueue(
                "create",
                &serde_json::json!({
                    "parentId": parent_id,
                    "title": if title.trim().is_empty() { url.clone() } else { title },
                    "url": url,
                }),
            )?;
            added += 1;
        }
        Ok(serde_json::json!({
            "found": total, "added": added, "skipped": skipped,
        }))
    }

    // ---------------- 下载扩展 ----------------
    /// 把内置的 MV3 扩展写到用户选的目录（写 zip 要额外依赖，直接摊开成文件夹更好改）
    fn export_extension(&self, args: &serde_json::Value) -> Result<serde_json::Value, KernelError> {
        let dir = str_arg(args, "dir")?;
        let target = PathBuf::from(shellexpand_home(&dir)).join("bookmark-bridge");
        std::fs::create_dir_all(&target)
            .map_err(|e| KernelError::Module(format!("创建目录失败：{e}")))?;
        const FILES: [(&str, &str); 5] = [
            (
                "manifest.json",
                include_str!("../../../extensions/bookmark-bridge/manifest.json"),
            ),
            (
                "background.js",
                include_str!("../../../extensions/bookmark-bridge/background.js"),
            ),
            (
                "popup.html",
                include_str!("../../../extensions/bookmark-bridge/popup.html"),
            ),
            (
                "popup.js",
                include_str!("../../../extensions/bookmark-bridge/popup.js"),
            ),
            (
                "README.md",
                include_str!("../../../extensions/bookmark-bridge/README.md"),
            ),
        ];
        for (name, content) in FILES {
            std::fs::write(target.join(name), content)
                .map_err(|e| KernelError::Module(format!("写入 {name} 失败：{e}")))?;
        }
        Ok(serde_json::json!({
            "dir": target.to_string_lossy(),
            "files": FILES.len(),
        }))
    }

    // ---------------- GitHub 备份 ----------------
    fn github_config(&self) -> serde_json::Value {
        serde_json::json!({
            "repo": self.setting_get("ghRepo").unwrap_or_default(),
            "path": self.setting_get("ghPath").unwrap_or_else(|| "consolekit/bookmarks.json".into()),
            "branch": self.setting_get("ghBranch").unwrap_or_else(|| "main".into()),
            "hasToken": self.setting_get("ghToken").map(|t| !t.is_empty()).unwrap_or(false),
        })
    }

    fn backup_github(&self) -> Result<serde_json::Value, KernelError> {
        let token = self
            .setting_get("ghToken")
            .filter(|t| !t.is_empty())
            .ok_or_else(|| KernelError::Module("还没填 GitHub Token".into()))?;
        let repo = self
            .setting_get("ghRepo")
            .filter(|r| r.contains('/'))
            .ok_or_else(|| KernelError::Module("仓库要写成 owner/repo".into()))?;
        let path = self
            .setting_get("ghPath")
            .filter(|p| !p.trim().is_empty())
            .unwrap_or_else(|| "consolekit/bookmarks.json".into());
        let branch = self
            .setting_get("ghBranch")
            .filter(|b| !b.trim().is_empty())
            .unwrap_or_else(|| "main".into());

        let snap = self.snapshot_get()?;
        if snap["tree"].is_null() {
            return Err(KernelError::Module("还没有书签快照".into()));
        }
        let content = serde_json::to_string_pretty(&serde_json::json!({
            "at": snap["at"],
            "tree": snap["tree"],
        }))
        .map_err(|e| KernelError::Module(e.to_string()))?;
        let b64 = base64::engine::general_purpose::STANDARD.encode(content.as_bytes());

        let url = format!("https://api.github.com/repos/{repo}/contents/{path}");
        let ua = "ConsoleKit-Bookmark";
        // 更新已有文件必须带 sha
        let mut sha: Option<String> = None;
        match ureq::get(&url)
            .header("Authorization", &format!("Bearer {token}"))
            .header("User-Agent", ua)
            .header("Accept", "application/vnd.github+json")
            .call()
        {
            Ok(mut r) => {
                let v: serde_json::Value = r
                    .body_mut()
                    .read_json()
                    .unwrap_or(serde_json::Value::Null);
                sha = v.get("sha").and_then(|x| x.as_str()).map(|s| s.to_string());
            }
            Err(ureq::Error::StatusCode(404)) => {}
            Err(e) => {
                return Err(KernelError::Module(format!("读取仓库文件失败：{e}")));
            }
        }

        let mut body = serde_json::json!({
            "message": format!("bookmarks backup {}", now_millis()),
            "content": b64,
            "branch": branch,
        });
        if let Some(s) = sha {
            body["sha"] = serde_json::Value::String(s);
        }
        let mut resp = ureq::put(&url)
            .header("Authorization", &format!("Bearer {token}"))
            .header("User-Agent", ua)
            .header("Accept", "application/vnd.github+json")
            .send_json(&body)
            .map_err(|e| KernelError::Module(format!("上传失败：{e}")))?;
        let out: serde_json::Value = resp
            .body_mut()
            .read_json()
            .unwrap_or(serde_json::Value::Null);

        let _ = self.db.with_conn(|conn| {
            conn.execute(
                "INSERT INTO bm_backup_log (at, target, status, detail) VALUES (?1, ?2, 'ok', ?3)",
                rusqlite::params![
                    now_millis(),
                    format!("{repo}/{path}"),
                    out.get("commit").and_then(|c| c.get("sha")).and_then(|s| s.as_str())
                ],
            )
            .map_err(|e| KernelError::Db(e.to_string()))
        });
        self.setting_set("lastBackupAt", &now_millis().to_string())?;

        Ok(serde_json::json!({
            "target": format!("{repo}/{path}"),
            "branch": branch,
            "url": out.get("content").and_then(|c| c.get("html_url")).cloned()
                .unwrap_or(serde_json::Value::Null),
            "sha": out.get("commit").and_then(|c| c.get("sha")).cloned()
                .unwrap_or(serde_json::Value::Null),
        }))
    }
}

fn today_stamp() -> String {
    // 只用于默认文件名：days since epoch → YYYYMMDD
    let z = now_millis() / 86_400_000 + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { yoe + era * 400 + 1 } else { yoe + era * 400 };
    format!("{y:04}{m:02}{d:02}")
}

/// Netscape 格式递归：文件夹 `<DT><H3>` + `<DL>`，书签 `<DT><A HREF>`
fn write_html_node(out: &mut String, node: &serde_json::Value, depth: usize) {
    let pad = "    ".repeat(depth);
    let name = html_escape(node.get("name").and_then(|v| v.as_str()).unwrap_or(""));
    let kind = node.get("type").and_then(|v| v.as_str()).unwrap_or("");
    if kind == "url" || node.get("url").is_some() {
        let url = html_escape(node.get("url").and_then(|v| v.as_str()).unwrap_or(""));
        let added = node
            .get("date_added")
            .and_then(|v| v.as_str())
            .and_then(|s| s.parse::<i64>().ok())
            .map(|us| us / 1_000_000)
            .unwrap_or(0);
        out.push_str(&format!(
            "{pad}<DT><A HREF=\"{url}\" ADD_DATE=\"{added}\">{name}</A>\n"
        ));
        return;
    }
    out.push_str(&format!("{pad}<DT><H3>{name}</H3>\n{pad}<DL><p>\n"));
    if let Some(children) = node.get("children").and_then(|v| v.as_array()) {
        for child in children {
            write_html_node(out, child, depth + 1);
        }
    }
    out.push_str(&format!("{pad}</DL><p>\n"));
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

// ---------------- 书签文件解析 ----------------
fn normalize_url(u: &str) -> String {
    u.trim().trim_end_matches('/').to_lowercase()
}

fn collect_snapshot_urls(node: &serde_json::Value, out: &mut std::collections::HashSet<String>) {
    if let Some(u) = node.get("url").and_then(|v| v.as_str()) {
        out.insert(normalize_url(u));
    }
    if let Some(children) = node.get("children").and_then(|v| v.as_array()) {
        for c in children {
            collect_snapshot_urls(c, out);
        }
    }
}

/// Netscape 书签文件：`<DT><A HREF="..." ADD_DATE="...">标题</A>`
fn parse_netscape_bookmarks(html: &str) -> Vec<(String, String)> {
    let lower = html.to_lowercase();
    let mut out = Vec::new();
    let mut cursor = 0usize;
    while let Some(rel) = lower[cursor..].find("<a ") {
        let start = cursor + rel;
        let Some(rel_end) = lower[start..].find("</a>") else { break };
        let end = start + rel_end;
        let segment = &html[start..end];
        let lower_seg = &lower[start..end];
        if let Some(href_pos) = lower_seg.find("href=\"") {
            let after = &segment[href_pos + 6..];
            if let Some(quote) = after.find('"') {
                let url = after[..quote].to_string();
                let title = segment
                    .split_once('>')
                    .map(|(_, t)| strip_tags(t))
                    .unwrap_or_default()
                    .trim()
                    .to_string();
                if url.starts_with("http://") || url.starts_with("https://") {
                    out.push((url, title));
                }
            }
        }
        cursor = end + 4;
    }
    out
}

fn strip_tags(s: &str) -> String {
    let mut out = String::new();
    let mut inside = false;
    for ch in s.chars() {
        match ch {
            '<' => inside = true,
            '>' => inside = false,
            _ if !inside => out.push(ch),
            _ => {}
        }
    }
    out
}

/// 浏览器导出的 JSON：`{ roots: { bookmark_bar|other|... , children: [...] } }`
fn parse_json_bookmarks(raw: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let Ok(v) = serde_json::from_str::<serde_json::Value>(raw) else {
        return out;
    };
    fn walk(node: &serde_json::Value, out: &mut Vec<(String, String)>) {
        if let Some(u) = node.get("url").and_then(|x| x.as_str()) {
            let title = node
                .get("name")
                .or_else(|| node.get("title"))
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string();
            out.push((u.to_string(), title));
        }
        if let Some(children) = node.get("children").and_then(|x| x.as_array()) {
            for c in children {
                walk(c, out);
            }
        }
    }
    match v.get("roots") {
        Some(roots) => {
            if let Some(obj) = roots.as_object() {
                for node in obj.values() {
                    walk(node, &mut out);
                }
            }
        }
        None => walk(&v, &mut out),
    }
    out
}

// ---------------- 本地桥 ----------------
fn http_header(key: &str, value: &str) -> Header {
    Header::from_bytes(key.as_bytes().to_vec(), value.as_bytes().to_vec())
        .expect("static header must be valid")
}

fn json_resp(status: u16, body: serde_json::Value) -> Response<std::io::Cursor<Vec<u8>>> {
    let mut resp = Response::from_string(body.to_string()).with_status_code(StatusCode(status));
    resp.add_header(http_header("Content-Type", "application/json; charset=utf-8"));
    // 扩展页面是 chrome-extension:// 源，跨源请求必须放行
    resp.add_header(http_header("Access-Control-Allow-Origin", "*"));
    resp.add_header(http_header("Access-Control-Allow-Headers", "content-type, x-ck-token"));
    resp.add_header(http_header("Access-Control-Allow-Methods", "GET, POST, OPTIONS"));
    resp.add_header(http_header("Cache-Control", "no-store"));
    resp
}

fn header_value(req: &tiny_http::Request, name: &str) -> Option<String> {
    req.headers()
        .iter()
        .find(|h| format!("{}", h.field).eq_ignore_ascii_case(name))
        .map(|h| h.value.as_str().to_string())
}

fn read_body(req: &mut tiny_http::Request) -> serde_json::Value {
    let mut raw = String::new();
    if req.as_reader().read_to_string(&mut raw).is_err() {
        return serde_json::Value::Null;
    }
    serde_json::from_str(&raw).unwrap_or(serde_json::Value::Null)
}

/// 处理一次桥请求
fn handle_http(handle: &BookmarkHandle, mut req: tiny_http::Request) {
    let method = format!("{}", req.method());
    let path = req.url().split('?').next().unwrap_or("").to_string();

    if method == "OPTIONS" {
        // 扩展的跨源 POST 会先发 preflight
        let _ = req.respond(json_resp(204, serde_json::json!({})));
        return;
    }

    // `/ping` 不校验 token：扩展用它探测「ConsoleKit 是否在跑」
    if path == "/ping" && method == "GET" {
        let status = handle.status().unwrap_or_else(|_| serde_json::json!({}));
        let _ = req.respond(json_resp(
            200,
            serde_json::json!({
                "ok": true,
                "app": "ConsoleKit",
                "port": status["port"],
                "hasSnapshot": status["hasSnapshot"],
            }),
        ));
        return;
    }

    let expected = handle.pair_token();
    let given = header_value(&req, "x-ck-token").unwrap_or_default();
    if given != expected {
        let _ = req.respond(json_resp(
            401,
            serde_json::json!({ "ok": false, "error": "配对码不对，请在 ConsoleKit 里重新复制" }),
        ));
        return;
    }

    // 浏览器身份：第一个连上的占位，别的浏览器一律拒绝（否则两边会互相覆盖快照、抢队列）
    let client_id = header_value(&req, "x-ck-client-id").unwrap_or_default();
    let client_name = header_value(&req, "x-ck-client-name").unwrap_or_default();
    if !handle.bind_client(&client_id, &client_name) {
        let bound = handle
            .setting_get("boundClientName")
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "另一个浏览器".into());
        let _ = req.respond(json_resp(
            409,
            serde_json::json!({
                "ok": false,
                "error": format!("已连接到 {bound}；要换浏览器请先在 ConsoleKit 里断开连接"),
            }),
        ));
        return;
    }

    let body = if method == "POST" {
        read_body(&mut req)
    } else {
        serde_json::Value::Null
    };

    let result: Result<serde_json::Value, KernelError> = match (method.as_str(), path.as_str()) {
        ("GET", "/status") => handle.status(),
        ("POST", "/pair") => {
            let _ = handle.setting_set("lastSeenAt", &now_millis().to_string());
            Ok(serde_json::json!({ "ok": true }))
        }
        ("POST", "/snapshot") => {
            let tree = body.get("tree").cloned().unwrap_or(serde_json::Value::Null);
            if tree.is_null() {
                Err(KernelError::Module("snapshot 缺少 tree".into()))
            } else {
                match handle.snapshot_save(&tree) {
                    Ok(r) => {
                        handle
                            .bus
                            .publish("bookmark.snapshot", &serde_json::json!({ "at": r["at"] }));
                        Ok(serde_json::json!({ "ok": true, "at": r["at"] }))
                    }
                    Err(e) => Err(e),
                }
            }
        }
        ("GET", "/ops") => {
            let _ = handle.setting_set("lastSeenAt", &now_millis().to_string());
            handle.op_list(50)
        }
        ("POST", "/ack") => {
            let id = body.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
            let ok = body.get("ok").and_then(|v| v.as_bool()).unwrap_or(false);
            let err = body.get("error").and_then(|v| v.as_str()).map(|s| s.to_string());
            handle.op_ack(id, ok, err)
        }
        _ => Ok(serde_json::json!({ "ok": false, "error": "unknown route" })),
    };

    match result {
        Ok(v) => {
            let _ = req.respond(json_resp(200, v));
        }
        Err(e) => {
            let _ = req.respond(json_resp(
                400,
                serde_json::json!({ "ok": false, "error": e.to_string() }),
            ));
        }
    }
}

/// 起桥线程；端口被占就往后试，最多 20 个。失败不致命（状态里 port=0）。
fn start_bridge(handle: BookmarkHandle) -> u16 {
    let mut last_err = String::new();
    for offset in 0..20u16 {
        let port = DEFAULT_PORT.saturating_add(offset);
        match Server::http(("127.0.0.1", port)) {
            Ok(server) => {
                handle.port.store(port, Ordering::Relaxed);
                let h = Arc::new(handle);
                std::thread::spawn(move || {
                    for request in server.incoming_requests() {
                        handle_http(&h, request);
                    }
                });
                return port;
            }
            Err(e) => last_err = e.to_string(),
        }
    }
    let _ = handle.setting_set("bridgeError", &last_err);
    0
}

pub struct BookmarkModule {
    handle: Arc<BookmarkHandle>,
}

impl BookmarkModule {
    pub fn new(db: Arc<KernelDb>, bus: Arc<EventBus>, data_dir: PathBuf) -> Self {
        let _ = std::fs::create_dir_all(&data_dir);
        let handle = Arc::new(BookmarkHandle {
            db,
            bus,
            data_dir: Arc::from(data_dir.as_path()),
            port: Arc::new(AtomicU16::new(0)),
        });
        let port = start_bridge(BookmarkHandle {
            db: handle.db.clone(),
            bus: handle.bus.clone(),
            data_dir: handle.data_dir.clone(),
            port: handle.port.clone(),
        });
        if port > 0 {
            handle
                .bus
                .publish("bookmark.bridge", &serde_json::json!({ "port": port }));
        }
        Self { handle }
    }
}

fn wrap(
    name: &str,
    f: impl Fn(serde_json::Value) -> Result<serde_json::Value, KernelError> + Send + Sync + 'static,
) -> CommandEntry {
    CommandEntry {
        name: name.to_string(),
        handler: Arc::new(f),
    }
}

impl DomainModule for BookmarkModule {
    fn id(&self) -> DomainId {
        DomainId::Bookmark
    }

    fn migrate(&self, db: &KernelDb) -> Result<(), KernelError> {
        for (version, sql) in MIGRATIONS {
            db.migrate("bookmark", *version, sql)?;
        }
        Ok(())
    }

    fn stats(&self, db: &KernelDb) -> Result<DomainStats, KernelError> {
        let count = db.with_conn(|conn| {
            conn.query_row("SELECT COUNT(*) FROM bm_ops", [], |r| r.get::<_, u64>(0))
                .map_err(|e| KernelError::Db(e.to_string()))
        })?;
        let connected = self
            .handle
            .setting_get("lastSeenAt")
            .and_then(|v| v.parse::<i64>().ok())
            .map(|t| now_millis() - t < 120_000)
            .unwrap_or(false);
        Ok(DomainStats {
            count,
            status: if connected { "idle".into() } else { "disabled".into() },
        })
    }

    fn commands(&self) -> Vec<CommandEntry> {
        vec![
            wrap("status", {
                let h = self.handle.clone();
                move |_| h.status()
            }),
            wrap("snapshot", {
                let h = self.handle.clone();
                move |_| h.snapshot_get()
            }),
            wrap("op_enqueue", {
                let h = self.handle.clone();
                move |args| {
                    let kind = str_arg(&args, "kind")?;
                    let payload = args.get("payload").cloned().unwrap_or(serde_json::Value::Null);
                    h.op_enqueue(&kind, &payload)
                }
            }),
            wrap("op_list", {
                let h = self.handle.clone();
                move |_| h.op_list(200)
            }),
            wrap("op_clear", {
                let h = self.handle.clone();
                move |_| h.op_clear()
            }),
            wrap("settings", {
                let h = self.handle.clone();
                move |_| Ok(h.github_config())
            }),
            wrap("settings_set", {
                let h = self.handle.clone();
                move |args| {
                    for (key, field) in [
                        ("ghRepo", "repo"),
                        ("ghPath", "path"),
                        ("ghBranch", "branch"),
                        ("ghToken", "token"),
                    ] {
                        if let Some(v) = args.get(field).and_then(|x| x.as_str()) {
                            h.setting_set(key, v.trim())?;
                        }
                    }
                    Ok(h.github_config())
                }
            }),
            wrap("unbind_client", {
                let h = self.handle.clone();
                move |_| h.unbind_client()
            }),
            wrap("import_file", {
                let h = self.handle.clone();
                move |args| h.import_file(&args)
            }),
            wrap("export_extension", {
                let h = self.handle.clone();
                move |args| h.export_extension(&args)
            }),
            wrap("reset_pair", {
                let h = self.handle.clone();
                move |_| Ok(serde_json::json!({ "pairToken": h.reset_pair_token() }))
            }),
            wrap("export_html", {
                let h = self.handle.clone();
                move |_| h.export_html()
            }),
            wrap("export_json", {
                let h = self.handle.clone();
                move |_| h.export_json()
            }),
            wrap("backup_github", {
                let h = self.handle.clone();
                move |_| h.backup_github()
            }),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ck_kernel::ModuleRegistry;

    fn setup() -> (Arc<KernelDb>, Arc<EventBus>, ModuleRegistry, PathBuf) {
        // 并行测试可能同毫秒：加个原子序号，避免落到同一个目录/库
        static SEQ: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "ck-bm-test-{}-{}-{n}",
            std::process::id(),
            now_millis()
        ));
        let _ = std::fs::create_dir_all(&dir);
        let db = Arc::new(KernelDb::open(&dir.join("test.db")).unwrap());
        let bus = Arc::new(EventBus::new());
        let mut registry = ModuleRegistry::new();
        registry.register(Arc::new(BookmarkModule::new(
            db.clone(),
            bus.clone(),
            dir.join("bookmark"),
        )));
        registry.migrate_all(&db).unwrap();
        (db, bus, registry, dir)
    }

    fn sample_tree() -> serde_json::Value {
        serde_json::json!({
            "roots": {
                "bookmark_bar": {
                    "id": "1", "name": "书签栏", "type": "folder",
                    "children": [
                        { "id": "10", "name": "Rust", "type": "url", "url": "https://rust-lang.org", "date_added": "13300000000000000" },
                        { "id": "11", "name": "文档", "type": "folder", "children": [
                            { "id": "12", "name": "MDN & more", "type": "url", "url": "https://developer.mozilla.org?a=1&b=2", "date_added": "13300000000000000" }
                        ] }
                    ]
                },
                "menu": { "id": "4", "name": "书签菜单", "type": "folder", "children": [
                    { "id": "40", "name": "Firefox 帮助", "type": "url", "url": "https://support.mozilla.org", "date_added": "13300000000000000" }
                ] },
                "other": { "id": "2", "name": "其他书签", "type": "folder", "children": [] },
                "synced": { "id": "3", "name": "移动设备书签", "type": "folder", "children": [] }
            }
        })
    }

    #[test]
    fn snapshot_roundtrip_and_status() {
        let (db, _bus, registry, dir) = setup();
        let empty = registry.call(&db, DomainId::Bookmark, "snapshot", serde_json::json!({})).unwrap();
        assert!(empty["tree"].is_null(), "初始没有快照");

        registry
            .call(
                &db,
                DomainId::Bookmark,
                "op_enqueue",
                serde_json::json!({ "kind": "create", "payload": { "parentId": "1", "title": "x" } }),
            )
            .unwrap();

        let status = registry.call(&db, DomainId::Bookmark, "status", serde_json::json!({})).unwrap();
        assert_eq!(status["pendingOps"], 1);
        assert_eq!(status["hasSnapshot"], false);
        assert!(!status["pairToken"].as_str().unwrap().is_empty(), "配对码要自动生成");
        assert!(status["port"].as_u64().unwrap() > 0, "桥应成功监听");

        // 快照：通过内部句柄写入（HTTP 层同理）
        let handle = BookmarkHandle {
            db: db.clone(),
            bus: Arc::new(EventBus::new()),
            data_dir: Arc::from(dir.as_path()),
            port: Arc::new(AtomicU16::new(0)),
        };
        handle.snapshot_save(&sample_tree()).unwrap();
        let got = registry.call(&db, DomainId::Bookmark, "snapshot", serde_json::json!({})).unwrap();
        assert!(got["at"].as_i64().unwrap() > 0);
        assert_eq!(got["tree"]["roots"]["bookmark_bar"]["children"][0]["name"], "Rust");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ops_lifecycle_and_kind_guard() {
        let (db, _bus, registry, dir) = setup();
        let a = registry
            .call(
                &db,
                DomainId::Bookmark,
                "op_enqueue",
                serde_json::json!({ "kind": "update", "payload": { "id": "10", "title": "新标题" } }),
            )
            .unwrap();
        let id = a["id"].as_i64().unwrap();

        let bad = registry.call(
            &db,
            DomainId::Bookmark,
            "op_enqueue",
            serde_json::json!({ "kind": "drop_table", "payload": {} }),
        );
        assert!(bad.is_err(), "未知操作应拒绝");

        let list = registry.call(&db, DomainId::Bookmark, "op_list", serde_json::json!({})).unwrap();
        assert_eq!(list["ops"].as_array().unwrap().len(), 1);
        assert_eq!(list["ops"][0]["kind"], "update");

        let handle = BookmarkHandle {
            db: db.clone(),
            bus: Arc::new(EventBus::new()),
            data_dir: Arc::from(dir.as_path()),
            port: Arc::new(AtomicU16::new(0)),
        };
        handle.op_ack(id, true, None).unwrap();
        let list2 = registry.call(&db, DomainId::Bookmark, "op_list", serde_json::json!({})).unwrap();
        assert_eq!(list2["ops"].as_array().unwrap().len(), 0, "ack 后不再出现在待执行里");

        let cleared = registry.call(&db, DomainId::Bookmark, "op_clear", serde_json::json!({})).unwrap();
        assert_eq!(cleared["removed"], 1);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn export_html_netscape_format() {
        let (db, _bus, registry, dir) = setup();
        let handle = BookmarkHandle {
            db: db.clone(),
            bus: Arc::new(EventBus::new()),
            data_dir: Arc::from(dir.as_path()),
            port: Arc::new(AtomicU16::new(0)),
        };
        assert!(handle.export_html().is_err(), "没快照时导出应报错");

        handle.snapshot_save(&sample_tree()).unwrap();
        let out = registry.call(&db, DomainId::Bookmark, "export_html", serde_json::json!({})).unwrap();
        let html = out["content"].as_str().unwrap();
        assert!(html.starts_with("<!DOCTYPE NETSCAPE-Bookmark-file-1>"));
        assert!(html.contains("<DT><H3>书签栏</H3>"), "文件夹应输出 H3");
        assert!(html.contains("<DT><H3>书签菜单</H3>"), "Firefox 的 menu 根也要导出");
        assert!(html.contains("<A HREF=\"https://rust-lang.org\""), "书签应输出 A");
        assert!(html.contains("MDN &amp; more"), "标题要转义");
        assert!(html.contains("developer.mozilla.org?a=1&amp;b=2"), "URL 里的 & 要转义");
        assert!(out["suggestedName"].as_str().unwrap().ends_with(".html"));

        let js = registry.call(&db, DomainId::Bookmark, "export_json", serde_json::json!({})).unwrap();
        assert!(js["content"].as_str().unwrap().contains("\"bookmark_bar\""));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn settings_roundtrip_masks_token() {
        let (db, _bus, registry, dir) = setup();
        let cfg = registry.call(&db, DomainId::Bookmark, "settings", serde_json::json!({})).unwrap();
        assert_eq!(cfg["hasToken"], false);
        assert_eq!(cfg["path"], "consolekit/bookmarks.json");

        registry
            .call(
                &db,
                DomainId::Bookmark,
                "settings_set",
                serde_json::json!({ "repo": "me/backup", "token": "ghp_x", "branch": "main" }),
            )
            .unwrap();
        let cfg2 = registry.call(&db, DomainId::Bookmark, "settings", serde_json::json!({})).unwrap();
        assert_eq!(cfg2["repo"], "me/backup");
        assert_eq!(cfg2["hasToken"], true);
        assert!(cfg2.get("token").is_none(), "接口不回传 token 本体");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn client_binding_rejects_second_browser() {
        let (db, _bus, _registry, dir) = setup();
        let h = BookmarkHandle {
            db: db.clone(),
            bus: Arc::new(EventBus::new()),
            data_dir: Arc::from(dir.as_path()),
            port: Arc::new(AtomicU16::new(0)),
        };
        assert!(h.bind_client("chrome-1", "Chrome"), "第一个客户端可绑定");
        assert!(h.bind_client("chrome-1", "Chrome"), "同一客户端再来一次仍放行");
        assert!(!h.bind_client("edge-2", "Edge"), "第二个浏览器应被拒绝");
        assert_eq!(h.setting_get("boundClientName").unwrap(), "Chrome");

        h.unbind_client().unwrap();
        assert!(h.bind_client("edge-2", "Edge"), "解绑后可以换浏览器");
        assert_eq!(h.setting_get("boundClientName").unwrap(), "Edge");

        // 老扩展不带身份时不应被拒（向后兼容）
        h.unbind_client().unwrap();
        assert!(h.bind_client("", ""));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn pair_token_reset_changes_value() {
        let (db, _bus, registry, dir) = setup();
        let s1 = registry.call(&db, DomainId::Bookmark, "status", serde_json::json!({})).unwrap();
        let t1 = s1["pairToken"].as_str().unwrap().to_string();
        let r = registry.call(&db, DomainId::Bookmark, "reset_pair", serde_json::json!({})).unwrap();
        let t2 = r["pairToken"].as_str().unwrap().to_string();
        assert_ne!(t1, t2);
        assert_eq!(t2.len(), 16);

        let _ = std::fs::remove_dir_all(&dir);
    }

}
