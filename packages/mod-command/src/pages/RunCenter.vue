<script setup lang="ts">
/**
 * R-01 运行中心：统计带（运行中 / 今日失败）+ 运行中卡 + 历史。
 * 状态全部来自事件流（store.running / store.outputs / store.runs）。
 */
import { computed, onMounted, ref } from 'vue'
import { useRouter } from 'vue-router'
import { PageHeader, ConfirmDialog } from '@ck/ui'
import { useCommandStore } from '../store'
import type { CommandRow } from '../store'

const router = useRouter()
const store = useCommandStore()
const confirmStop = ref<CommandRow | null>(null)

onMounted(() => void store.init())

const runningCards = computed(() =>
  store.runningList.map(({ itemId, runId }) => ({
    item: store.items.find((it) => it.id === itemId),
    itemId,
    runId,
    lines: (store.outputs[runId] ?? []).slice(-3),
  })).filter((c) => c.item)
)

const historyRows = computed(() =>
  store.runs.slice(0, 20).map((r) => ({
    ...r,
    name: store.items.find((it) => it.id === r.itemId)?.name ?? `#${r.itemId}`,
  }))
)

async function confirmStopYes() {
  if (confirmStop.value) await store.stop(confirmStop.value.id)
  confirmStop.value = null
}

function fmtTime(ms: number | null): string {
  if (!ms) return '—'
  const d = new Date(ms * 1000)
  const hm = `${String(d.getHours()).padStart(2, '0')}:${String(d.getMinutes()).padStart(2, '0')}`
  return `${d.getMonth() + 1}/${d.getDate()} ${hm}`
}
</script>

<template>
  <div class="runs-page">
    <PageHeader title="运行" :count="`${store.runningList.length} 个任务`" back-label="工作台" @back="router.push('/')" />

    <!-- 统计带 -->
    <div class="stats">
      <div class="stat">
        <span class="label">运行中</span>
        <span class="value">{{ store.runningList.length }}</span>
      </div>
      <div class="stat">
        <span class="label">今日失败</span>
        <span class="value" :class="{ danger: store.todayFailures > 0 }">{{ store.todayFailures }}</span>
      </div>
      <div class="stat">
        <span class="label">历史记录</span>
        <span class="value">{{ store.runs.length }}</span>
      </div>
    </div>

    <!-- 运行中 -->
    <section class="section">
      <div class="section-head">
        <h3>运行中</h3>
        <span class="count">{{ store.runningList.length }}</span>
      </div>
      <div v-if="runningCards.length === 0" class="empty">当前没有任务在跑。去命令库启动一条。</div>
      <div v-for="card in runningCards" :key="card.runId" class="run-card">
        <div class="card-head">
          <span class="dot" />
          <span class="name">{{ card.item!.name }}</span>
        </div>
        <pre class="tail mono">{{ card.lines.join('\n') || '（等待输出…）' }}</pre>
        <div class="card-foot">
          <button class="btn ghost" type="button" @click="router.push('/command')">查看</button>
          <button class="btn danger" type="button" @click="confirmStop = card.item!">停止</button>
        </div>
      </div>
    </section>

    <!-- 历史 -->
    <section class="section">
      <div class="section-head">
        <h3>历史</h3>
        <span class="count">最近 {{ historyRows.length }} 次</span>
      </div>
      <div class="history">
        <div
          v-for="r in historyRows"
          :key="r.id"
          class="hrow"
          :class="{ failed: r.exitCode !== null && r.exitCode !== 0 }"
        >
          <span class="h-time mono">{{ fmtTime(r.startedAt) }}</span>
          <span class="h-name">{{ r.name }}</span>
          <span class="h-exit mono" :class="{ ok: r.exitCode === 0, bad: r.exitCode !== null && r.exitCode !== 0 }">
            {{ r.exitCode === null ? '运行中' : `退出 ${r.exitCode}` }}
          </span>
        </div>
        <div v-if="historyRows.length === 0" class="empty">还没有运行记录。</div>
      </div>
    </section>

    <!-- F-01 停止确认框：回显对象与后果（brief §5.2） -->
    <ConfirmDialog
      :open="confirmStop !== null"
      :title="`停止 ${confirmStop?.name ?? ''}？`"
      :description="`这会终止「${confirmStop?.name ?? ''}」及其全部子进程。已写入磁盘的文件不会回滚。`"
      :detail="[`任务：${confirmStop?.name ?? ''}`, '方式：终止进程树（pipe 模式，M1）']"
      confirm-text="停止运行"
      danger
      @confirm="confirmStopYes"
      @cancel="confirmStop = null"
    />
  </div>
</template>

<style scoped>
.runs-page {
  display: flex;
  flex-direction: column;
  gap: 18px;
  height: 100%;
  overflow: auto;
}
.stats {
  display: flex;
  gap: 16px;
}
.stat {
  flex: 1;
  height: 80px;
  border-radius: var(--ck-radius-l);
  background: var(--ck-panel);
  border: 1px solid var(--ck-line);
  padding: 14px 16px;
  display: flex;
  flex-direction: column;
  gap: 4px;
}
.label {
  font-size: 11px;
  color: var(--ck-on-surface-3);
}
.value {
  font-size: 22px;
  line-height: 26px;
  font-weight: 500;
}
.value.danger {
  color: var(--ck-danger);
}
.section {
  display: flex;
  flex-direction: column;
  gap: 10px;
}
.section-head {
  display: flex;
  align-items: center;
  gap: 8px;
}
.section-head h3 {
  margin: 0;
  font-size: 13px;
  font-weight: 600;
}
.count {
  font-size: 11px;
  color: var(--ck-on-surface-3);
}
.run-card {
  border-radius: var(--ck-radius-l);
  background: var(--ck-panel);
  border: 1px solid var(--ck-line);
  padding: 12px 14px;
  display: flex;
  flex-direction: column;
  gap: 8px;
}
.card-head {
  display: flex;
  align-items: center;
  gap: 8px;
}
.dot {
  width: 6px;
  height: 6px;
  border-radius: 3px;
  background: var(--ck-success);
}
.name {
  font-size: 13px;
  font-weight: 500;
}
.tail {
  margin: 0;
  padding: 8px 10px;
  min-height: 54px;
  border-radius: var(--ck-radius-m);
  background: #0e1116;
  color: #c9d1d9;
  font-size: 11px;
  line-height: 16px;
  white-space: pre-wrap;
  word-break: break-all;
}
.card-foot {
  display: flex;
  justify-content: flex-end;
  gap: 8px;
}
.btn {
  height: 26px;
  padding: 0 12px;
  border: none;
  border-radius: var(--ck-radius-m);
  font-size: 11px;
  cursor: pointer;
  font-family: var(--ck-font);
}
.btn.ghost {
  background: var(--ck-panel-sunken);
  color: var(--ck-on-surface-2);
}
.btn.danger {
  background: var(--ck-danger-soft);
  color: var(--ck-danger);
  font-weight: 500;
}
.history {
  border-radius: var(--ck-radius-l);
  background: var(--ck-panel);
  border: 1px solid var(--ck-line);
  overflow: hidden;
}
.hrow {
  display: flex;
  align-items: center;
  gap: 14px;
  height: 40px;
  padding: 0 14px;
  border-bottom: 1px solid var(--ck-line);
  position: relative;
}
.hrow:last-child {
  border-bottom: none;
}
.hrow.failed::before {
  content: '';
  position: absolute;
  left: 0;
  top: 0;
  bottom: 0;
  width: 2px;
  background: var(--ck-danger);
}
.h-time {
  width: 96px;
  flex: none;
  font-size: 11px;
  color: var(--ck-on-surface-3);
}
.h-name {
  flex: 1;
  min-width: 0;
  font-size: 13px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.h-exit {
  font-size: 11px;
  color: var(--ck-on-surface-3);
}
.h-exit.ok {
  color: var(--ck-on-surface-3);
}
.h-exit.bad {
  color: var(--ck-danger);
}
.mono {
  font-family: var(--ck-mono);
}
.empty {
  padding: 20px 0;
  text-align: center;
  color: var(--ck-on-surface-3);
  font-size: 12px;
}
</style>
