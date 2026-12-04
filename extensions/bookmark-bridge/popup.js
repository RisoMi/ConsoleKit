/** 弹窗：保存端口/配对码 → 验证 /pair → 触发一次同步 */
const $ = (id) => document.getElementById(id)

async function load() {
  const c = await chrome.storage.local.get({ port: 47821, token: '', lastSync: 0, lastError: '' })
  $('port').value = c.port
  $('token').value = c.token
  $('last').textContent = c.lastSync ? new Date(c.lastSync).toLocaleString() : '从未'

  if (c.lastError) {
    setStatus(c.lastError, true)
  } else {
    // /ping 不需要配对码：用来区分「ConsoleKit 没开」和「配对码不对」
    try {
      const res = await fetch(`http://127.0.0.1:${c.port}/ping`)
      const body = await res.json()
      setStatus(body && body.ok ? `已连接 ConsoleKit（端口 ${c.port}）` : 'ConsoleKit 无响应', !body || !body.ok)
    } catch {
      setStatus('ConsoleKit 没在运行，或被防火墙挡住', true)
    }
  }
}

function setStatus(text, isErr = false) {
  const el = $('status')
  el.textContent = text
  el.classList.toggle('err', isErr)
}

async function save() {
  const port = Number($('port').value.trim() || 47821)
  const token = $('token').value.trim()
  if (!Number.isInteger(port) || port <= 0 || port > 65535) {
    setStatus('端口不合法', true)
    return
  }
  if (!token) {
    setStatus('配对码不能为空（在 ConsoleKit 书签页复制）', true)
    return
  }
  await chrome.storage.local.set({ port, token, lastError: '' })
}

$('pair').addEventListener('click', async () => {
  $('pair').disabled = true
  try {
    await save()
    const r = await chrome.runtime.sendMessage({ type: 'pair' })
    if (r && r.ok) setStatus('已连接，书签已同步给 ConsoleKit')
    else setStatus((r && r.error) || '连接失败', true)
    await load()
  } finally {
    $('pair').disabled = false
  }
})

$('sync').addEventListener('click', async () => {
  $('sync').disabled = true
  try {
    await save()
    const r = await chrome.runtime.sendMessage({ type: 'sync' })
    if (r && r.error) setStatus(r.error, true)
    else setStatus(`同步完成${r && r.applied ? `，执行了 ${r.applied} 条改动` : ''}`)
    await load()
  } finally {
    $('sync').disabled = false
  }
})

void load()
