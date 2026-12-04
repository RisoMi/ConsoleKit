// Firefox 版扩展逻辑测试：browser.* Promise API + 四根树 + separator 过滤
// 运行：node extensions/bookmark-bridge/test-firefox.mjs
import fs from 'node:fs'
import vm from 'node:vm'
import path from 'node:path'
import { fileURLToPath } from 'node:url'

const here = path.dirname(fileURLToPath(import.meta.url))
const code = fs.readFileSync(path.join(here, 'background.js'), 'utf8')

const calls = []
const requests = []

// Firefox 的真实结构：root → menu / toolbar / unfiled / mobile（比 Chrome 多一个 menu）
let tree = {
  id: 'root________',
  title: '',
  children: [
    {
      id: 'menu________',
      title: '书签菜单',
      type: 'folder',
      children: [
        {
          id: 'm1',
          title: 'Firefox 帮助',
          url: 'https://support.mozilla.org/',
          type: 'bookmark',
          dateAdded: 1700000000000,
        },
      ],
    },
    {
      id: 'toolbar_____',
      title: '书签工具栏',
      type: 'folder',
      children: [
        {
          id: 't1',
          title: 'MDN',
          url: 'https://developer.mozilla.org/',
          type: 'bookmark',
          dateAdded: 1700000001000,
        },
        { id: 'sep-1', type: 'separator', index: 1 },
      ],
    },
    { id: 'unfiled_____', title: '其他书签', type: 'folder', children: [] },
    { id: 'mobile______', title: '移动设备书签', type: 'folder', children: [] },
  ],
}

const browser = {
  storage: {
    local: {
      _s: { port: 47821, token: 'fxtoken', lastSync: 0, lastError: '' },
      async get(defaults) {
        return { ...defaults, ...this._s }
      },
      async set(patch) {
        Object.assign(this._s, patch)
      },
    },
  },
  bookmarks: {
    async getTree() {
      return [tree]
    },
    async create(o) {
      calls.push(['create', o])
      return { id: 'new-1', ...o }
    },
    async update(id, p) {
      calls.push(['update', id, p])
      return { id, ...p }
    },
    async remove(id) {
      calls.push(['remove', id])
    },
    async removeTree(id) {
      calls.push(['removeTree', id])
    },
    async move(id, d) {
      calls.push(['move', id, d])
    },
    async get(id) {
      // 模拟：t1 是书签，folder-1 是文件夹
      return [id === 'folder-1' ? { id, type: 'folder', title: 'f' } : { id, url: 'https://x.example.com' }]
    },
  },
  alarms: { create: () => {}, onAlarm: { addListener: () => {} } },
  runtime: {
    onInstalled: { addListener: () => {} },
    onStartup: { addListener: () => {} },
    onMessage: {
      addListener: (fn) => {
        sandbox.__onMessage = fn
      },
    },
  },
}

let round = 0
const fetchStub = async (url, init = {}) => {
  const p = url.replace(/^http:\/\/127\.0\.0\.1:\d+/, '')
  const headers = init.headers || {}
  requests.push({
    path: p,
    method: init.method || 'GET',
    body: init.body ? JSON.parse(init.body) : null,
    clientId: headers['X-CK-Client-Id'],
    clientName: headers['X-CK-Client-Name'],
  })
  let payload = { ok: true }
  if (p === '/ops') {
    round++
    payload =
      round === 1
        ? {
            ops: [
              { id: 11, kind: 'create', payload: { parentId: 'toolbar_____', title: '新收藏', url: 'https://new.example.com' } },
              { id: 12, kind: 'remove', payload: { id: 'folder-1' } },
              { id: 13, kind: 'move', payload: { id: 't1', parentId: 'unfiled_____', index: 0 } },
            ],
          }
        : { ops: [] }
  } else if (p === '/snapshot') {
    payload = { ok: true, at: 1 }
  }
  return { ok: true, status: 200, text: async () => JSON.stringify(payload) }
}

const sandbox = {
  browser, // 只有 browser，没有 chrome：验证走 browser 分支
  fetch: fetchStub,
  console,
  setTimeout,
  clearTimeout,
  URL,
  Date,
  JSON,
  Promise,
  Number,
  String,
  Math,
  navigator: { userAgent: 'Mozilla/5.0 (Windows NT 10.0; rv:133.0) Gecko/20100101 Firefox/133.0' },
  crypto: { randomUUID: () => 'fx-cid-1' },
}
sandbox.globalThis = sandbox
vm.createContext(sandbox)
vm.runInContext(code, sandbox, { filename: 'background.js' })

const send = (msg) =>
  new Promise((resolve) => {
    const ret = sandbox.__onMessage(msg, null, resolve)
    if (ret !== true) resolve(undefined)
  })

const r = await send({ type: 'sync' })
const snap = requests.filter((x) => x.path === '/snapshot').at(-1)?.body?.tree
const roots = snap?.roots

const assertions = [
  ['sync 执行了 3 条操作', r && r.applied === 3],
  ['浏览器识别为 Firefox', requests[0]?.clientName === 'Firefox'],
  ['根按 id 映射成 4 个：bookmark_bar/menu/other/synced', roots && ['bookmark_bar', 'menu', 'other', 'synced'].every((k) => roots[k])],
  ['toolbar 映射到 bookmark_bar 且标题正确', roots?.bookmark_bar?.name === '书签工具栏'],
  ['menu 根保留下来（Chrome 没有这个根）', roots?.menu?.name === '书签菜单' && roots?.menu?.children?.length === 1],
  ['separator 被过滤掉', roots?.bookmark_bar?.children?.length === 1],
  ['type=bookmark 的节点转成 url 节点', roots?.bookmark_bar?.children?.[0]?.type === 'url' && roots?.bookmark_bar?.children?.[0]?.name === 'MDN'],
  ['dateAdded 毫秒转微秒', roots?.bookmark_bar?.children?.[0]?.date_added === '1700000001000000'],
  ['文件夹节点 type=folder', roots?.menu?.type === 'folder'],
  [
    '文件夹删除走 removeTree（Firefox 语义一致）',
    calls.some((c) => c[0] === 'removeTree' && c[1] === 'folder-1'),
  ],
  ['move 带目标父级与索引', calls.some((c) => c[0] === 'move' && c[1] === 't1' && c[2].parentId === 'unfiled_____')],
]

let failed = 0
for (const [name, ok] of assertions) {
  console.log(`${ok ? '✓' : '✗'} ${name}`)
  if (!ok) failed++
}
console.log('\n请求序列:', requests.map((x) => `${x.method} ${x.path}`).join(' → '))
console.log('bookmarks 调用:', calls.map((c) => c[0]).join(' → '))
process.exit(failed ? 1 : 0)
