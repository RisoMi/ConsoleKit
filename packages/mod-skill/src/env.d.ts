/** import.meta.env 最小声明：仅 mod-skill 的 ?demo= 开关使用；壳用 vite/client 全量声明 */
interface ImportMetaEnv {
  readonly DEV: boolean
  readonly MODE: string
}

interface ImportMeta {
  readonly env: ImportMetaEnv
}

declare module '*.vue' {
  import type { DefineComponent } from 'vue'
  const component: DefineComponent<object, object, unknown>
  export default component
}
