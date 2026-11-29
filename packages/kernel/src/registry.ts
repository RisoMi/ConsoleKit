/**
 * 前端模块注册表（方案 §3.3）
 * 壳是唯一调用方；拔掉任一 register(...)，壳照常启动、其余域完整可用（R8 拔模块测试的 TS 侧依据）。
 */
import type { DomainId, DomainModule, DomainRoute, DomainStats, PaletteItem } from './contract'

export class DomainRegistry {
  private modules = new Map<DomainId, DomainModule>()

  register(module: DomainModule): void {
    if (this.modules.has(module.id)) {
      throw new Error(`domain module "${module.id}" registered twice`)
    }
    this.modules.set(module.id, module)
  }

  get(id: DomainId): DomainModule | undefined {
    return this.modules.get(id)
  }

  all(): DomainModule[] {
    return [...this.modules.values()]
  }

  ids(): DomainId[] {
    return [...this.modules.keys()]
  }

  /**
   * 路由装配：统一加域前缀，模块内感知不到全局 router（R4 的前端对应物）。
   * ⚠ 模块路由片写的是相对 path（如 'editor' / 'terminal'），必须补 '/' 分隔，
   * 否则拼出 /skilleditor、/commandterminal —— 与真实跳转路径不匹配，
   * 表现为空 router-view 的**白屏**（曾实机踩坑：技能编辑器 / 终端）。
   */
  assembleRoutes(): Array<DomainRoute & { fullPath: string }> {
    return this.all().flatMap((m) =>
      m.routes.map((r) => {
        const sub = r.path.replace(/^\/+/, '')
        return { ...r, fullPath: sub ? `/${m.id}/${sub}` : `/${m.id}` }
      })
    )
  }

  /** W-02 面板数据源：聚合各域 palette.search，壳不感知模块清单（§6.3 跨域检索） */
  paletteSearch(query: string): PaletteItem[] {
    const out: PaletteItem[] = []
    for (const m of this.all()) {
      try {
        out.push(...m.palette.search(query))
      } catch {
        // 单域检索失败不拖垮面板
      }
    }
    return out
  }

  /** 首页统计：并行取三域，不联表（§6.3） */
  async statsAll(): Promise<Array<{ id: DomainId; stats: DomainStats }>> {
    return Promise.all(
      this.all().map(async (m) => ({ id: m.id, stats: await m.stats() }))
    )
  }
}
