/**
 * ConsoleKit 书签桥 —— service worker。
 *
 * 职责：
 * 1. 把浏览器书签全树推给 ConsoleKit（`POST /snapshot`）；
 * 2. 拉取 ConsoleKit 排的操作队列（`GET /ops`），用 chrome.bookmarks API 执行，逐个 ack；
 * 3. 执行完立刻回推快照，保证 UI 看到的是浏览器真实状态。
 *
 * 为什么走扩展：Chromium 书签默认加密存储（kEncryptBookmarks），外部改文件会被忽略/覆盖；
 * chrome.bookmarks 的改动由浏览器自己打标记，云同步不会回滚。
 */

const DEFAULTS = { port: 47821, token: '', lastSync: 0, lastError: '' }

async function cfg() {
  return chrome.storage.local.get(DEFAULTS)
}

/**
 * 浏览器身份：ConsoleKit 一次只绑一个浏览器（两个扩展同时连会互相覆盖快照、抢操作队列）。
 * clientId 首次生成后存下来；名字只用于提示。
 */
async function clientInfo() {
  const c = await chrome.storage.local.get({ clientId: '', clientName: '' })
  if (c.clientId) return c
  const ua = navigator.userAgent
  const name = /Edg\//.test(ua)
    ? 'Edge'
    : /Brave/.test(ua)
      ? 'Brave'
      : /Vivaldi/.test(ua)
        ? 'Vivaldi'
        : /OPR\//.test(ua)
          ? 'Opera'
          : 'Chrome'
  const id = crypto.randomUUID ? crypto.randomUUID() : `c-${Date.now()}-${Math.random()}`
  await chrome.storage.local.set({ clientId: id, clientName: name })
  return { clientId: id, clientName: name }
}

function baseUrl(c) {
  return `http://127.0.0.1:${c.port}`
}

async function api(path, init = {}) {
  const c = await cfg()
  if (!c.token) throw new Error('还没填配对码')
  const who = await clientInfo()
  const res = await fetch(baseUrl(c) + path, {
    ...init,
    headers: {
      'Content-Type': 'application/json',
      'X-CK-Token': c.token,
      'X-CK-Client-Id': who.clientId,
      'X-CK-Client-Name': who.clientName,
      ...(init.headers || {}),
    },
  })
  const text = await res.text()
  let body = null
  try {
    body = text ? JSON.parse(text) : null
  } catch {
    body = { raw: text }
  }
  if (!res.ok) throw new Error((body && body.error) || `${path} → HTTP ${res.status}`)
  return body
}

/** chrome.bookmarks 的节点 → Chromium Bookmarks 文件格式（Rust 侧按 name/type/date_added 读） */
function toChromium(node) {
  const out = { id: String(node.id), name: node.title || '', type: node.url ? 'url' : 'folder' }
  if (node.url) out.url = node.url
  if (typeof node.dateAdded === 'number') out.date_added = String(Math.round(node.dateAdded * 1000))
  if (typeof node.dateGroupModified === 'number') {
    out.date_modified = String(Math.round(node.dateGroupModified * 1000))
  }
  if (Array.isArray(node.children)) out.children = node.children.map(toChromium)
  return out
}

async function pushSnapshot() {
  // getTree 返回单元素数组，children 顺序固定为 [书签栏, 其他书签, 移动设备书签]
  const [root] = await chrome.bookmarks.getTree()
  const [bar, other, synced] = root.children || []
  const tree = { roots: {} }
  if (bar) tree.roots.bookmark_bar = toChromium(bar)
  if (other) tree.roots.other = toChromium(other)
  if (synced) tree.roots.synced = toChromium(synced)
  await api('/snapshot', { method: 'POST', body: JSON.stringify({ tree }) })
}

/** 执行一条操作；返回 chrome 产生的节点（create 用得到，便于前端选中新建项） */
async function runOp(op) {
  const p = op.payload || {}
  switch (op.kind) {
    case 'create': {
      const created = await chrome.bookmarks.create({
        parentId: String(p.parentId),
        title: p.title || '新建书签',
        ...(p.url ? { url: p.url } : {}),
      })
      return { createdId: String(created.id) }
    }
    case 'update': {
      const patch = {}
      if (typeof p.title === 'string') patch.title = p.title
      if (typeof p.url === 'string') patch.url = p.url
      const updated = await chrome.bookmarks.update(String(p.id), patch)
      return { updatedId: String(updated.id) }
    }
    case 'remove': {
      const id = String(p.id)
      const [node] = await chrome.bookmarks.get(id)
      if (node && node.url) await chrome.bookmarks.remove(id)
      else await chrome.bookmarks.removeTree(id)
      return {}
    }
    case 'move': {
      const dest = { parentId: String(p.parentId) }
      if (typeof p.index === 'number') dest.index = p.index
      await chrome.bookmarks.move(String(p.id), dest)
      return {}
    }
    default:
      throw new Error(`未知操作：${op.kind}`)
  }
}

let running = false

async function syncOnce() {
  if (running) return { skipped: true }
  running = true
  try {
    const { ops = [] } = (await api('/ops')) || {}
    let changed = false
    for (const op of ops) {
      let result = { id: op.id, ok: true }
      try {
        const extra = await runOp(op)
        result = { ...result, ...extra }
        changed = true
      } catch (e) {
        result = { id: op.id, ok: false, error: String((e && e.message) || e) }
      }
      await api('/ack', { method: 'POST', body: JSON.stringify(result) })
    }
    if (changed || ops.length === 0) {
      // 没有操作时也推一次：让 ConsoleKit 能判断「已连接 + 数据新鲜」
      await pushSnapshot()
    }
    await chrome.storage.local.set({ lastSync: Date.now(), lastError: '' })
    return { applied: ops.length }
  } catch (e) {
    await chrome.storage.local.set({ lastError: String((e && e.message) || e) })
    return { error: String((e && e.message) || e) }
  } finally {
    running = false
  }
}

chrome.runtime.onInstalled.addListener(() => {
  chrome.alarms.create('ck-tick', { periodInMinutes: 1 })
})

chrome.runtime.onStartup.addListener(() => {
  chrome.alarms.create('ck-tick', { periodInMinutes: 1 })
})

chrome.alarms.onAlarm.addListener((alarm) => {
  if (alarm.name === 'ck-tick') void syncOnce()
})

chrome.runtime.onMessage.addListener((msg, _sender, sendResponse) => {
  if (msg && msg.type === 'sync') {
    syncOnce().then(sendResponse)
    return true
  }
  if (msg && msg.type === 'pair') {
    ;(async () => {
      try {
        await api('/pair', { method: 'POST', body: '{}' })
        await pushSnapshot()
        await chrome.storage.local.set({ lastError: '', lastSync: Date.now() })
        sendResponse({ ok: true })
      } catch (e) {
        const error = String((e && e.message) || e)
        await chrome.storage.local.set({ lastError: error })
        sendResponse({ ok: false, error })
      }
    })()
    return true
  }
  return false
})
